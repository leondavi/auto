#!/bin/sh
# Measure one Claude Code transcript: how the agent used its context window.
#
#   sh measure.sh <transcript.jsonl> <relevant.txt>   # prints one JSON object
#
# Claude Code writes one JSON line per event. Every API call ("turn") is an
# assistant message with a usage block; one call can be split across several
# lines with the same message id, so turns are counted by id, in order.
#
#   turns          API calls the agent made (its iterations)
#   ctx_peak       the largest context one call carried: input + cache read +
#                  cache write tokens. Auto-compact fires near the window.
#   ctx_first_edit the context when the agent made its first edit (null if none)
#   ctx_sum        every call's context added up: what the agent re-read in total
#   out_tokens     tokens it wrote
#   compactions    "compact_boundary" events (full compaction of the context)
#   microcompactions "microcompact_boundary" events (old tool output cleared)
#   tool_calls, by_tool
#   result_chars   characters of tool output that entered the context
#   rel_chars      the part of it from calls that touched a relevant path
#   ctx_first      the first call's context: Claude Code's system prompt,
#                  tools and the task, before the agent has read anything
#   ctx_growth     ctx_peak - ctx_first: what the work itself added
#   handover_chars tool output that was the previous agent's findings
#                  (reading findings.md, or the subagent's report): counted
#                  apart, and left out of result_chars and focus, because a
#                  KAT packet arrives in the prompt, not through a tool
#   focus          rel_chars / result_chars
#   repeat_reads   Read calls on a file already read (same path)
#   log_calls      calls whose input names something under logs/
set -eu
tr=${1:?transcript} rel=${2:?relevant.txt}
frags=$(grep -v '^[[:space:]]*#' "$rel" | grep . | jq -R . | jq -sc .)
jq -s -c --argjson rel "$frags" '
  def ctx: (.input_tokens // 0) + (.cache_read_input_tokens // 0) + (.cache_creation_input_tokens // 0);
  # assistant calls, first line per message id, in order
  (reduce (.[] | select(.type == "assistant" and .message.usage != null)) as $e
     ({seen: {}, list: []};
      if .seen[$e.message.id] then . else .seen[$e.message.id] = true | .list += [$e] end)
   | .list) as $turns
  | ($turns | map(.message.usage | ctx)) as $ctx
  # tool calls, unique by id, with the index of the turn that made them
  | ([.[] | select(.type == "assistant") | .message.id as $mid
       | .message.content[]? | select(.type == "tool_use") | {id, name, input: (.input | tostring), mid: $mid}]
     | unique_by(.id)) as $calls
  | ([$turns[] | .message.id] | to_entries | map({key: .value, value: .key}) | from_entries) as $turn_of
  | ([.[] | select(.type == "user") | .message.content | arrays | .[] | select(.type == "tool_result")
       | {id: .tool_use_id,
          chars: (if (.content | type) == "string" then (.content | length)
                  else ([.content[]? | (.text // "") | length] | add // 0) end)}]
     | map({key: .id, value: .chars}) | from_entries) as $res
  | ($calls | map(. + {chars: ($res[.id] // 0),
                       handover: (.name == "Agent" or .name == "Task" or (.input | contains("findings.md"))),
                       relevant: (.input as $i | any($rel[]; . as $f | $i | contains($f)))})) as $all
  | [$all[] | select(.handover | not)] as $c
  | ([$c[] | select(.name == "Edit" or .name == "Write" or .name == "MultiEdit")][0]) as $edit
  | ([$c[] | select(.name == "Read") | (.input | fromjson? | .file_path // "")]
     | group_by(.) | map(length - 1) | add // 0) as $rereads
  | ([$c[].chars] | add // 0) as $rc
  | ([$c[] | select(.relevant) | .chars] | add // 0) as $relc
  | {
      model: ([$turns[] | .message.model | select(startswith("<") | not)][0] // null),
      turns: ($turns | length),
      ctx_peak: ($ctx | max // 0),
      ctx_first: ($ctx | first // 0),
      ctx_growth: (($ctx | max // 0) - ($ctx | first // 0)),
      ctx_final: ($ctx | last // 0),
      ctx_first_edit: (if $edit then $ctx[$turn_of[$edit.mid]] else null end),
      ctx_sum: ($ctx | add // 0),
      out_tokens: ([$turns[] | .message.usage.output_tokens // 0] | add // 0),
      compactions: ([.[] | select(.type == "system" and .subtype == "compact_boundary")] | length),
      compact_pre_tokens: [.[] | select(.type == "system" and .subtype == "compact_boundary") | .compactMetadata.preTokens // null],
      microcompactions: ([.[] | select(.type == "system" and .subtype == "microcompact_boundary")] | length),
      tool_calls: ($all | length),
      handover_chars: ([$all[] | select(.handover) | .chars] | add // 0),
      by_tool: ($all | group_by(.name) | map({key: .[0].name, value: length}) | from_entries),
      result_chars: $rc,
      rel_chars: $relc,
      focus: (if $rc > 0 then (($relc / $rc * 1000 | round) / 1000) else null end),
      repeat_reads: $rereads,
      log_calls: ([$all[] | select(.input | test("logs/"))] | length)
    }' "$tr"
