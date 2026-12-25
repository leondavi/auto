# The dashboard

Watch every auto run, live, in your browser: what's running right now, what finished, what failed and why.

```bash
auto dashboard
```

auto starts a small web server on your own computer, prints its address (`http://127.0.0.1:7410/`) and opens it in your browser. It updates by itself.

**In the background or in this terminal?** `auto dashboard` asks first:

- **Background:** it keeps serving for up to **4 hours**, even after you close the terminal or quit `auto ui`, then stops by itself. Stop it sooner with `auto dashboard --stop`, or from `auto ui`. `auto dashboard --status` shows where it is and how long it has left, and so does the page's footer (*stops by itself in 3h 12m*).
- **This terminal:** it serves until you press Ctrl+C.

Skip the question with `--background` or `--foreground`. Without a terminal (a script, a pipe, an agent's shell) there is no one to ask, so `auto dashboard` needs one of the two flags and otherwise exits with status 1, naming them.

**From the UI**, press **`w`** or click **dashboard** at the top right. The first time, auto asks the same question: keep it running in the background, or only while `auto ui` is open. Once one is running, the chip reads *dashboard live*, with the time left for a background one. Pressing `w` then opens it, or offers to stop a background one.

## What you'll see

| Tab | What it shows |
|---|---|
| **Overview** | Headline numbers for the last 7 days (runs, success rate, spend, tokens and the share served from the prompt cache, median duration), with a 14-day sparkline under runs and spend. Cards for every run happening **right now** with live progress and the units in flight. A chart of runs, spend, tokens (cached and fresh input) or success rate over 14 or 30 days: click a day to list its runs. **Why attempts failed** (check failed, timed out, cost cap, changed nothing, a read-only folder changed, agent error) and **Spend by flow**, both for the last 7 days and both clickable. Then your chains (complete, broken, and the broken ones still waiting for `auto resume`, with the command), your tags, runs that need attention, and the most recent runs. |
| **Runs** | Every run, newest first, with the total spend of what's listed. Filter by status (running, done, error, interrupted), source (CLI, UI, CI), flow, agent, tag, time range or day, by **issue** (retried, fallback agent, refused calls, cost cap, check failed, timed out, changed nothing, read-only folder changed, agent error) and by **cost** (at least $0.10, $1, $5 or $10). Search by flow, file, folder, tag or error text. Sort by status, flow, start, duration, tokens or cost. The tokens column also shows how much came from the prompt cache. Click a run for the details. |
| **Flows** | Each flow in your folders: how often it ran, success rate, median time, cost, and its last 20 results at a glance. A saved chain shows its links, how many of its runs completed or broke, its last run and any broken run still waiting for a resume. Files that can't be loaded (a broken flow, or an `auto.config.json` that doesn't parse) are named above the cards, with the error. |
| **Handovers** | Every [agent handover](agent-handover.md): work moved from one agent conversation to another. Each shows its stage (draft → released → accepted, or cancelled), who hands to whom, how the source's and the target's checks went, its processes and what needs attention. |
| **Timers** | Every [timer](timers.md), active and ended: its state (a stop or flush asked for shows as *Stopping after its run*), runs (and skipped ticks), schedule, what it spent against its cap, when it runs next, since when it is paused, or why it ended, and recent flushes. Click one for its page (see [Timers](#timers) below). Read-only: stop or flush timers with `auto timer` or in `auto ui`. |
| **Agents** | Each agent: installed or not, units it finished, the share of its attempts that succeeded, time per attempt, and what it cost. With retries and fallback, each agent is credited with exactly its own attempts, time and spend. When claude fails and codex takes over, claude's failed attempts and their cost stay with claude. |

A run's page shows its status, timing, agent and model, folder and options, plus the exact command to **run it again** (with its folders, note, tags and arguments for the agent; not the `timer:` or `handover:` tags auto adds itself). The totals say how many retries and fallbacks it took and **why** (for example *after 1 check failed*), how many tool calls were refused, and how much of the input the prompt cache served. When more than one agent spent money, **Cost by agent** splits it.

Below that is every unit (one per file with `--each`; with `--batch N`, one per batch, named *Batch 2 · 5 files* with its files listed) and every attempt inside it. Failed units, and retried ones in a short run, are open. Each attempt shows:

- its agent, the retry number or the fallback, and **why it happened** (*retry 1 · after check failed*, *fallback · after timed out*);
- why it failed, in the same words the Overview groups by;
- each step's output, error, tokens, cost and prompt cache (*84% cached · 19.7k written*), its model, and, for a continued conversation, the conversation's whole cost that auto didn't count twice;
- the `--check` result. A failed check whose output was too long to keep shows its full size, the **first failure** line and where the **whole log** is saved (with a Copy button). The retry was told all three;
- the files it changed in a **read-only folder**, when it did (such an attempt isn't retried).

The **Timeline** tab draws each unit as a bar across the run. You can see what ran in parallel, how long each part took, and where an attempt failed (red) before a retry or fallback agent took over. A **Raw JSON** tab and a **JSON** button give you everything.

## Comparing two runs

Press **Compare** on a run's page (or `x`) to set it beside the previous run of the same flow, or pick any two runs: in **Runs**, press `x` on one row and then on another. The page shows A in slate and B in the brand gradient, with B's change against A:

- duration, cost, input tokens, the share served from the cache, cache writes, output tokens, units (or links) ok, retries and refused calls;
- the options that differ (agent, model, jobs, batch, retries, fallback, check, timeout, cost cap, note, targets);
- each unit against its counterpart (matched by its files), or each chain link against the one in the same place.

The link (`#/compare?a=<id>&b=<id>`) can be shared or bookmarked.

## Chains

[Chains](chains.md) appear in **Runs** with a rail of their links (●─●─✗─○) and a status: *complete*, *broken at 2/3*, *running* or *interrupted*. Badges say when links hand on **findings** (red when findings were refused) and how many links **share a conversation**. Chain runs count once in the totals, and their spend is counted from the flow runs themselves.

A chain's page draws its links as a **pipeline**, left to right (stacked on a phone):

- each link's status, agent and model, time and cost; the running link glows softly;
- on the arrow after a link: the files it handed over, its check (✓), and the findings packets crossing it. A flow that failed is marked on its link; a refused handover is marked on the arrow after it;
- links that continued the previous link's conversation (`"session": "continue"`) are joined by one gradient **thread**;
- in a resumed chain, reused links are dimmed and a flag marks where the resume started.

Click a link, or move with `←` `→` and press Enter, to see its details below: agent, conversation (continued, a new one, or asked to continue but its agent started a new one), time, cost, tokens and cache, the files it handed over, its check, what it changed, its options, and the findings it made and received. **Cost by link** and **Cost by agent** show where the money went. The `auto resume` command to continue a broken chain is in the header.

In **Runs**, click the arrow on a chain row (or press `→` on it) to see its links right there: each link's status, agent, time and cost, and why it failed. Click a link to open its run. A link's own page says which chain it belongs to and shows the chain's resume command.

## Findings (KAT)

A chain whose links hand on [findings](chains.md#findings-kat) gets a **Findings** tab. It shows the chain as a track, live while it runs:

- each link as a stage: waiting, running, ok, broken or reused;
- under each link that made a packet, the gate's verdict (**accepted**, **trimmed** or **refused**), its size against its budget, the claims it kept and the claims the budget dropped, its hypotheses, and how many quotes auto verified and how many it couldn't find;
- where the packet went: the next link, and further when the links in between changed nothing (*carried past link 2*);
- on each receiving link, which packets it received and that auto looked at them again on delivery.

Click a packet (on the track or on a pipeline arrow) to open it: its summary, each claim with its quotes (`file:line`, the quoted text, *verified*), its hypotheses with how to test them, open questions, where to look next, and what the gate did (demotions, evidence left out, trims). **Look again now** reads every quoted file again, as `auto kat show` does, and marks each quote *fresh*, *moved*, *changed* or *stale*. It only reads files inside the folders the packet allows, and changes nothing. The `auto kat show` and `auto kat check` commands are ready to copy. A link such as `#/runs/<id>?tab=findings&packet=1` opens a packet directly.

## Resuming a failed run

A flow run that failed or was interrupted shows a **Continue this run** panel with `auto resume <id>`, ready to copy, and how many units it would keep and how many it would run again. Below it are the variants:

- `--note "what to do differently"` adds a note for every unit that runs again.
- `--recheck` is for when you fixed the files by hand: auto checks them again without running an agent.
- `--continue` reopens each failed unit's own agent conversation. It's offered only when a conversation was recorded with an agent that can reopen one (Claude Code, Gemini CLI, Copilot, Codex).

A chain's link is continued through its chain, and a run made by `auto handover` through the handover, so neither shows the panel. A run that was already resumed says so instead, with a link to the resume.

A resume's page says which run it continued (and the first run, after several resumes), whether it rechecked or continued conversations, the note, and how many units it kept and ran again. Kept units are greyed out and marked *kept from* and the run's id; their time and cost count on the run they came from, never again on the resume, in the totals, the Agents tab or the Overview. A unit checked with `--recheck` is marked *rechecked, no agent*. In **Runs**, a resume has a *resume* badge and a run that was resumed reads *· resumed*. A run that history no longer has (it keeps the newest 500) shows as a plain id.

## Timers

A timer's page (`#/timers/<id>`) shows:

- its state, runs (ok and failed) and skipped ticks, schedule, spend against its cap, when it runs next (or when it ended, and why), when it started and its folder;
- a stop or flush someone asked for (who, and whether it waits for the run in progress), or that its process has gone quiet (the computer may have slept);
- **What ends it:** its count, its lifetime and when that runs out, its cost cap (and the most one run may spend), how many failed runs in a row end it, and its `--until` and `--if` commands, with the last check and its output when it didn't pass;
- each run, numbered as `auto timer show` numbers them, with a link to the run, its cost, and why a failed one failed;
- its pauses, and the commands to copy: `auto timer status`, `pause` (or `resume`), `stop` and `wait --next`. Its runs in the Runs list are one click away (**Its runs**: the `timer:<id>` tag).

## Tags

Runs started with `--tag` (or with `AUTO_TAGS` set) show their tags as chips on the run lists, the run page and the chain page. Click a tag anywhere to list only the runs with that tag. Click it again to clear it, or pick one from the **All tags** menu. A link such as `http://127.0.0.1:7410/#/runs?tag=weekly` opens that list directly. The Overview's **Tags** card shows each tag's last 7 days: runs, success rate and spend, counted the same way as the headline numbers.

## Handovers

An agent handover moves work from one agent conversation to another (same agent or a different one) in checked steps. The **Handovers** tab (`5`) lists every handover, newest first. Each row shows:

- its name (such as *amber-otter*) and title, the repository and branch;
- the agents, from → to;
- the stage rail: draft ●─ released ●─ accepted ●, or a cancelled one stopped at ✕;
- how many release checks (the source's R1–R5) and accept checks (the target's A1–A5) passed (✓) or failed (✗);
- its processes: how many were alive at the last check, and an **orphan risk** badge when one would stop with the source agent's session;
- when it was last checked.

Filter by stage, or show only the handovers that **need attention**.

Click one for its page:

- **Next.** Who acts now (the source or the target) and exactly what to type, ready to copy. Once released, the target's easy way in is `auto takeover <name>`, or you can tell the other agent: "take over <name> with auto". `auto handover check --id <name>` runs the checks again, and `auto handover status --id <name>` shows where it stands. Run them in the handover's repository.
- **Conversations.** The command that reopens each side's agent conversation where it left off: the source, the conversation that wrote the brief (when it wasn't the source itself), and the target.
- **Release and Accept.** Each check with ✓ or ✗ and the problems or warnings it found, including the target's freeze check (did the work change after the release?).
- **Processes.** Each process the source left running: alive or not, who owns it now, whether it would stop with the source agent, and how old its log is. These are the facts **as of the last check**, and the page says how long ago that was. The dashboard never checks a process itself; run `auto handover check` to refresh them.
- The repository, branch, commit and brief fingerprint, the handover's folder (`.auto/handovers/<id>`, ready to copy), the questions (open, answered, assumed, waived), the timeline, and the runs it made.

**Needs attention** applies only to open handovers (draft or released). A handover needs attention when:

- its latest check failed;
- a process that should be running isn't, would stop with the source agent, or its log has gone quiet for longer than the brief allows;
- questions have been open for more than 15 minutes;
- it was released more than 30 minutes ago and nobody has accepted it;
- its processes were last checked more than an hour ago.

These handovers also appear in the Overview, in the **Agent handovers** card (with the next command to run) and under **Needs attention**. The tab shows how many there are.

Runs made by `auto handover --to <agent>` carry a `handover` tag. Click it to open the handover. On a run's page, a step that ran in an agent conversation shows a **conversation** chip. Copy reopens that conversation.

**Privacy.** The dashboard reads a small copy of each handover's state that the handover commands write to the history folder (`handovers/`). That copy holds no brief text, and auto masks secrets in commands and problems before writing it. The dashboard never opens your repositories or briefs. It keeps the newest 200 handovers.

## Cost caps

A run or chain started with `--max-cost` (or a flow's `max_cost`) shows **Spend / cap** on its page: what it spent so far against the cap it started with. A cap you raised at the terminal prompt isn't recorded, so the gauge can read past 100%. A run stopped by its cap says so in a callout, with the next step ready to copy: `auto resume <id> --max-cost`, which keeps the links or units that finished. A run `auto resume` doesn't take (a comparison, or a handover's run) gets its own command with `--max-cost` instead. Type the new cap at the end. A link's cap is its chain's, so it's shown on the chain's page.

## Statuses

| Status | Meaning |
|---|---|
| **Running** | auto is working on it now. |
| **Done** | Every unit succeeded. |
| **Error** | At least one unit failed (after any retries and fallbacks), or the run couldn't start. The run's error says how many failed and why, e.g. `2 of 5 runs failed; notes.md: no target file was changed`. Runs recorded before auto 0.2.0 get their reason from the attempts they kept, or say "no reason recorded (run predates auto 0.2.0)". |
| **Interrupted** | The process stopped reporting before the run finished: Ctrl+C, a closed terminal or a crash. A run stopped with Ctrl+C shows as running for up to 30 seconds, then as interrupted. Its duration ends at its last sign of life. |

## Keyboard

| Key | Does |
|---|---|
| `1` `2` `3` `4` `5` `6` | Overview · Runs · Flows · Agents · Handovers · Timers |
| `/` | Search runs |
| `j` / `k` | Move through runs or handovers; `Enter` opens one |
| `→` / `←` | Show or hide a chain's links in **Runs**; move between links in a chain's pipeline |
| `x` | Compare: this run with its previous one, or mark two runs in **Runs** |
| `c` | On a run's page: copy the command that resumes it (or runs it again) |
| `Esc` | Back to the list |
| `r` | Refresh now |
| `Shift`+`T` | Theme: auto, dark or light |
| `?` | All shortcuts |

## Good to know

- **Where the numbers come from.** Every figure is computed from the run records auto writes while it works; nothing is sampled, made up or filled in.
  - Tokens and cost are exactly what each agent CLI reported. When an agent reports nothing, you see "—", never $0.00.
  - A compare run's cost includes its judge.
  - The only estimate is a live run's time left, and it says so.
- **Where the data lives.** Each run is a small file in one history folder for your user account, whichever auto folder or project it ran in, so one dashboard shows them all. auto keeps the newest 500, plus failed or interrupted runs you could still resume for 14 days (at most 1,000 in all). Other JSON files in an old `<auto home>/runs` folder (a project's own `runs/`) are not listed. The folder is shown at the bottom of the page:
  - **macOS:** `~/Library/Application Support/auto/runs`
  - **Linux:** `~/.local/state/auto/runs`
  - **Windows:** `%LOCALAPPDATA%\auto\runs`

  Set `AUTO_HISTORY_DIR` to use another folder, or `AUTO_NO_HISTORY=1` to stop recording. Runs recorded by earlier versions in `<auto home>/runs/` still show up. [Timers](timers.md) are kept in its `timers/` folder.
- **One dashboard for everything.** Starting the dashboard again, from any folder or from `auto ui`, reuses the one already running.
- **When it stops answering.** If the server stops (it was stopped, a background one reached its 4 hours, or the computer slept), the header reads *Offline* or *Not updating* within about 25 seconds, and the page keeps retrying. It never shows old numbers as live.
- **Tokens and cost** appear for runs whose output auto captured as JSON (`--each`, `--jobs`, `--json`, `--report`, `--max-cost`, or any run whose output isn't a terminal: a pipe, a script, CI) with agents that report them (Claude Code, Gemini CLI, Codex). A single run in your terminal streams its output live; the dashboard shows that output too, but tokens and cost appear as "—" (and refused tool calls aren't counted).
- **Options.**
  - `auto dashboard --port 8080` picks a port.
  - `--port 0` picks any free one.
  - `--no-open` prints the address without opening a browser.
  - A second `auto dashboard` for the same home reuses the one already running.
- **Over SSH**, forward the port: `ssh -L 7410:127.0.0.1:7410 your-server`, then open `http://127.0.0.1:7410/` locally. Use the same port number on both ends: the dashboard only answers requests addressed to its own port, so forwarding to another local port (`-L 8000:127.0.0.1:7410`) gets "invalid Host". If 7410 is taken on your machine, start the dashboard with `--port` set to a port that is free on both machines.
- **Security.**
  - The server listens on `127.0.0.1` only and is read-only. It starts no agent runs: every action is a command for you to copy and run.
  - It reads a chain's saved findings only from the run history folder. **Look again now** reads the files a packet quotes, read-only and only inside the folders the packet was allowed.
  - It rejects requests addressed to any other host name or port, which protects against DNS-rebinding attacks.
  - It rejects requests that other websites' pages make in the background, including other servers on this computer. A plain link to the dashboard from elsewhere still opens it.
  - It allows no inline scripts.
  - Other people who can log in to the same computer can open it too. That's the same as most local development servers.
