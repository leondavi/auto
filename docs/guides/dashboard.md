# The dashboard

Watch every auto run, live, in your browser: what's running right now, what finished, what failed and why.

```bash
auto dashboard
```

auto starts a small web server on your own computer, prints its address (`http://127.0.0.1:7410/`) and opens it in your browser. It updates by itself.

**In the background or in this terminal?** `auto dashboard` asks first:

- **Background:** it keeps serving for up to **4 hours**, even after you close the terminal or quit `auto ui`, then stops by itself. Stop it sooner with `auto dashboard --stop`, or from `auto ui`. `auto dashboard --status` shows where it is and how long it has left.
- **This terminal:** it serves until you press Ctrl+C.

Skip the question with `--background` or `--foreground`. Scripts and pipes are never asked: they get the foreground server.

**From the UI**, press **`w`** or click **dashboard** at the top right. The first time, auto asks the same question: keep it running in the background, or only while `auto ui` is open. Once one is running, the chip reads *dashboard live*, with the time left for a background one. Pressing `w` then opens it, or offers to stop a background one.

## What you'll see

| Tab | What it shows |
|---|---|
| **Overview** | Headline numbers for the last 7 days (runs, success rate, spend, tokens, median duration), cards for every run happening **right now** with live progress and the units in flight, a 14-day activity chart, runs that need attention, and the most recent runs. |
| **Runs** | Every run, newest first. Filter by status (running, done, error, interrupted), source (CLI, UI, CI), flow, agent and time range, or search by flow, file, folder or error text. Click a run for the details. |
| **Flows** | Each flow in your folders: how often it ran, success rate, median time, cost, and its last 20 results at a glance. |
| **Agents** | Each agent: installed or not, units it finished, the share of its attempts that succeeded, time per attempt, and what it cost. With retries and fallback, each agent is credited with exactly its own attempts, time and spend. When claude fails and codex takes over, claude's failed attempts and their cost stay with claude. |

A run's page shows its status, timing, agent, folder and options, plus the exact command to **run it again**. Below that is every unit (one per file with `--each`) and every attempt inside it. Each attempt shows its agent, the retry number and any fallback, then the agent's output, the error and the `--check` result. The **Timeline** tab draws each unit as a bar across the run. You can see what ran in parallel, how long each part took, and where an attempt failed (red) before a retry or fallback agent took over. A **Raw JSON** tab and a **Download JSON** button give you everything.

## Chains

[Chains](chains.md) appear in **Runs** with a rail of their links (●─●─✗─○) and a status: *complete*, *broken at 2/3*, *running* or *interrupted*. A chain's page shows every link, what it handed to the next one, where it broke and the `auto resume` command to continue. A flow that failed is marked on its link; a refused handover is marked on the arrow after it. Chain runs count once in the totals, and their spend is counted from the flow runs themselves.

## Statuses

| Status | Meaning |
|---|---|
| **Running** | auto is working on it now. |
| **Done** | Every unit succeeded. |
| **Error** | At least one unit failed (after any retries and fallbacks), or the run couldn't start. |
| **Interrupted** | The process stopped reporting before the run finished: Ctrl+C, a closed terminal or a crash. A run stopped with Ctrl+C shows as running for up to 30 seconds, then as interrupted. Its duration ends at its last sign of life. |

## Keyboard

| Key | Does |
|---|---|
| `1` `2` `3` `4` | Overview · Runs · Flows · Agents |
| `/` | Search runs |
| `j` / `k` | Move through runs; `Enter` opens one |
| `Esc` | Back to the list |
| `r` | Refresh now |
| `Shift`+`T` | Theme: auto, dark or light |
| `?` | All shortcuts |

## Good to know

- **Where the numbers come from.** Every figure is computed from the run records auto writes while it works; nothing is sampled, made up or filled in.
  - Tokens and cost are exactly what each agent CLI reported. When an agent reports nothing, you see "—", never $0.00.
  - A compare run's cost includes its judge.
  - The only estimate is a live run's time left, and it says so.
- **Where the data lives.** Each run is a small file in one history folder for your user account, whichever auto folder or project it ran in, so one dashboard shows them all. auto keeps the newest 500. The folder is shown at the bottom of the page:
  - **macOS:** `~/Library/Application Support/auto/runs`
  - **Linux:** `~/.local/state/auto/runs`
  - **Windows:** `%LOCALAPPDATA%\auto\runs`

  Set `AUTO_HISTORY_DIR` to use another folder, or `AUTO_NO_HISTORY=1` to stop recording. Runs recorded by earlier versions in `<auto home>/runs/` still show up.
- **One dashboard for everything.** Starting the dashboard again, from any folder or from `auto ui`, reuses the one already running.
- **Tokens and cost** appear for runs whose output auto captured as JSON (`--each`, `--jobs`, `--json`, `--report`, CI) with agents that report them (Claude Code, Gemini CLI, Codex). A single run in your terminal streams its output live; the dashboard shows that output too, but tokens and cost appear as "—".
- **Options.**
  - `auto dashboard --port 8080` picks a port.
  - `--port 0` picks any free one.
  - `--no-open` prints the address without opening a browser.
  - A second `auto dashboard` for the same home reuses the one already running.
- **Over SSH**, forward the port: `ssh -L 7410:127.0.0.1:7410 your-server`, then open `http://127.0.0.1:7410/` locally.
- **Security.**
  - The server listens on `127.0.0.1` only and is read-only.
  - It rejects requests addressed to any other host name, which protects against DNS-rebinding attacks.
  - It allows no inline scripts.
  - Other people who can log in to the same computer can open it too. That's the same as most local development servers.
