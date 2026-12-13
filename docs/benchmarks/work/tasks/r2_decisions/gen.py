#!/usr/bin/env python3
"""Generate the r2_decisions task repository (repo/). Deterministic.

Eight questions about what a company decided, answered from a year of meeting
notes and emails. Every answer changed at least once, or has a proposal or a
draft that looks like a decision. The current answers (checked in check.sh):

  q1 audit-log retention, days ........ 60   (90 Feb, 30 Mar, 60 Sep; 45 proposed Oct, parked)
  q2 who approved it .................. Priya Raman
  q3 SMS provider today ............... Kestrel   (Pingly chosen May, switched after an outage)
  q4 search API p95 target, ms ........ 250  (300 Jan; 200 proposed and rejected; 250 Jul)
  q5 billing exporter owner ........... Data Platform   (moved from Payments in the June reorg)
  q6 Q4 code freeze starts ............ 2026-11-23   (moved from 2026-11-16)
  q7 engineers per on-call rotation ... 2    (3 proposed, rejected)
  q8 Postgres 17 upgrade .............. postponed   (not cancelled; to Q1 2027)
"""
import json, os, random, textwrap

R = random.Random(7)
here = os.path.dirname(os.path.abspath(__file__))
repo = os.path.join(here, "repo")


def w(rel, text):
    p = os.path.join(repo, rel)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w") as f:
        f.write(textwrap.dedent(text).lstrip("\n"))


PEOPLE = ["Priya Raman (Legal)", "Marco Ilic (Security)", "Dana Wu (Platform)", "Tom Becker (Payments)",
          "Aisha Khan (Data Platform)", "Leo Martins (Search)", "Ruth Okafor (SRE)", "Ivan Petrov (Finance)"]

TEAMS = ["Mobile", "Web", "Growth", "Support tooling", "Identity", "Analytics", "Infra", "QA", "Docs", "Partnerships"]
TOPICS = ["the onboarding flow", "the settings page", "CI build times", "the error budget report", "the A/B test framework",
          "dependency upgrades", "the release checklist", "the support macros", "the status page", "flaky end-to-end tests",
          "the design tokens", "the staging environment", "the admin console", "the export wizard", "the feature-flag cleanup"]
STATES = ["is on track", "slipped a week", "needs a reviewer", "is blocked on legal review", "shipped to 10% of users",
          "is waiting for design", "was demoed; feedback positive", "moves to next sprint", "has an owner now", "is done"]
OTHER = ["Hiring: two backend offers out, one accepted.", "Offsite venue shortlist circulated; vote by Friday.",
         "Laptop refresh: the new batch arrives next month.", "Reminder to file expenses before the 25th.",
         "Holiday calendar published.", "Security training completion is at 84%.",
         "Quarterly planning template sent out.", "Customer advisory board meets in two weeks."]
def filler_item():
    if R.random() < 0.25:
        return R.choice(OTHER)
    return f"{R.choice(TEAMS)}: {R.choice(TOPICS)} {R.choice(STATES)}."


def meeting(date, title, attendees, items, extra_filler=None):
    lines = [f"# {title}: {date}\n", f"Attendees: {', '.join(attendees)}\n", "## Notes\n"]
    n = extra_filler if extra_filler is not None else R.randint(5, 9)
    body = list(items) + [filler_item() for _ in range(n)]
    R.shuffle(body)
    lines += [f"- {b}" for b in body]
    return "\n".join(lines) + "\n"


notes = [
    ("notes/2026-01-12-platform.md", "Platform sync", [
        "Search API: the p95 latency SLO stays at 300 ms for now.",
        "On-call: current rotation is two engineers (primary and secondary).",
    ]),
    ("notes/2026-01-26-eng-leads.md", "Engineering leads", [
        "Postgres 17 upgrade planned for Q3.",
        "Billing exporter remains owned by Payments.",
    ]),
    ("notes/2026-02-03-security.md", "Security review", [
        "DECISION: audit logs are retained for 90 days.",
        "Marco Ilic to update the logging pipeline config.",
    ]),
    ("notes/2026-02-19-finance.md", "Finance and infra costs", [
        "Log storage costs are up 40% quarter on quarter, mostly audit logs.",
        "Ivan Petrov asks Security to reconsider audit-log retention.",
    ]),
    ("notes/2026-03-17-security.md", "Security review", [
        "DECISION: audit-log retention reduced to 30 days to cut storage costs. Approved by Marco Ilic.",
        "Legal not present; Priya to be informed.",
    ]),
    ("notes/2026-03-24-search.md", "Search team", [
        "Proposal from Leo: tighten the search API p95 target to 200 ms.",
        "Ruth: 200 ms is not achievable before the index rewrite. Proposal rejected; revisit after the rewrite.",
    ]),
    ("notes/2026-04-08-messaging.md", "Messaging vendors", [
        "SMS provider shortlist: Kestrel, Pingly, Talkwave.",
        "Talkwave dropped: no EU data residency.",
    ]),
    ("notes/2026-04-21-oncall.md", "On-call retro", [
        "Proposal: three engineers per rotation to reduce burnout.",
        "Discussed; agreed to keep two per rotation and add a weekly handoff instead. Proposal for three rejected.",
    ]),
    ("notes/2026-05-12-messaging.md", "Messaging vendors", [
        "DECISION: Pingly selected as SMS provider (price, EU residency).",
        "Kestrel kept as the fallback option.",
    ]),
    ("notes/2026-06-01-reorg.md", "Reorg announcement", [
        "As of today the billing exporter moves from Payments to Data Platform. Owner: Aisha Khan.",
        "Payments keeps the invoicing service.",
    ]),
    ("notes/2026-06-15-payments.md", "Payments team", [
        "Pingly contract signed for 12 months.",
        "Handover of the billing exporter to Data Platform complete.",
    ]),
    ("notes/2026-07-02-search.md", "Search team", [
        "Index rewrite shipped.",
        "DECISION: search API p95 latency target is now 250 ms (was 300 ms). Agreed with SRE.",
    ]),
    ("notes/2026-07-20-eng-leads.md", "Engineering leads", [
        "Postgres 17 upgrade still on track for Q3; dry run in staging next week.",
    ]),
    ("notes/2026-08-11-incident.md", "Incident review: SMS outage", [
        "Pingly had a 9-hour outage on 2026-08-06; two-factor codes failed for EU users.",
        "Action: evaluate switching to Kestrel. Owner: Dana Wu.",
    ]),
    ("notes/2026-08-24-eng-leads.md", "Engineering leads", [
        "Postgres 17 dry run found an extension incompatibility (pg_partman). Upgrade on hold until fixed.",
    ]),
    ("notes/2026-09-08-legal-security.md", "Legal and Security", [
        "Legal review: 30 days of audit logs does not meet the customer contracts (60 days minimum).",
        "DECISION: audit-log retention is 60 days. Approved: Priya Raman (Head of Legal). Marco Ilic agrees.",
    ]),
    ("notes/2026-09-29-eng-leads.md", "Engineering leads", [
        "Someone asked whether the Postgres 17 upgrade is cancelled. Dana: no, it is postponed to Q1 2027, after the pg_partman fix ships.",
    ]),
    ("notes/2026-10-06-release.md", "Release planning", [
        "Q4 release code freeze starts on 2026-11-16.",
        "Release captain: Ruth Okafor.",
    ]),
    ("notes/2026-10-20-finance.md", "Finance and infra costs", [
        "Ivan proposes audit-log retention of 45 days as a compromise on storage.",
        "Parked: no decision; Legal's 60-day minimum stands unless contracts change.",
    ]),
    ("notes/2026-10-27-release.md", "Release planning", [
        "Freeze moved: the Q4 release code freeze now starts on 2026-11-23, one week later, to fit the payments migration.",
    ]),
    ("notes/2026-11-03-data-platform.md", "Data Platform", [
        "Payments asked to take the billing exporter back. Declined: it stays with Data Platform.",
    ]),
    ("notes/2026-11-10-oncall.md", "On-call retro", [
        "Weekly handoff working well; no change to rotation size.",
    ]),
]
for path, title, items in notes:
    date = path.split("/")[1][:10]
    w(path, meeting(date, title, R.sample(PEOPLE, 4), items))

# Pure-noise meetings: weekly team syncs through the year.
import datetime
d = datetime.date(2026, 1, 8)
while d < datetime.date(2026, 11, 28):
    team = R.choice(TEAMS)
    w(f"notes/{d.isoformat()}-{team.lower().replace(' ', '-')}.md",
      meeting(d.isoformat(), f"{team} weekly", R.sample(PEOPLE, 3), [], R.randint(7, 12)))
    d += datetime.timedelta(days=R.choice([6, 7, 8, 9]))

# Amendment 2: eight more storylines (q9-q16), each with a decision that was
# reversed, a proposal that was rejected or parked, and a draft or an email
# that looks like a decision. STORIES: (question, answer form, first, proposal,
# final, decision month/day pairs).
STORIES = [
    ("q9", "What is the maximum upload size for the docs portal, in MB?", "a number", "50", "200", "100", "MB",
     "docs portal maximum upload size"),
    ("q10", "What is the default page size of the public API?", "a number", "100", "500", "50", "items",
     "public API default page size"),
    ("q11", "Which VPN provider do employees use?", "a provider's name", "Tunnelly", "Meshgate", "Ironvale", "",
     "employee VPN provider"),
    ("q12", "Which tool pages the on-call engineer?", "a tool's name", "PagerBell", "OpsHorn", "Alertwise", "",
     "on-call paging tool"),
    ("q13", "What is the minimum password length for staff accounts?", "a number", "10", "16", "12", "characters",
     "minimum staff password length"),
    ("q14", "How often are production databases backed up, in hours?", "a number", "24", "1", "6", "hours",
     "production database backup interval"),
    ("q15", "In which cloud region does the staging environment run?", "a region name", "eu-west-1", "us-east-2", "eu-central-1", "",
     "staging environment region"),
    ("q16", "What is the maximum number of seats on the Team plan?", "a number", "25", "100", "50", "seats",
     "Team plan seat limit"),
]
STORY_TRUTH = {}
USED = set()
months = list(range(1, 12))
for q, question, form, first, proposal, final, unit, topic in STORIES:
    m1, m2, m3, m4 = sorted(R.sample(months, 4))
    def d(m):
        while True:
            date = f"2026-{m:02d}-{R.randint(2, 27):02d}"
            if not any(x.startswith(f"notes/{date}-{team.lower().replace(' ', '-')}-") for x in USED):
                return date
    u = f" {unit}" if unit else ""
    team = R.choice(TEAMS)
    f1 = f"notes/{d(m1)}-{team.lower().replace(' ', '-')}-decisions.md"
    f2 = f"notes/{d(m2)}-{team.lower().replace(' ', '-')}-review.md"
    f3 = f"notes/{d(m3)}-{team.lower().replace(' ', '-')}-decisions.md"
    f4 = f"notes/{d(m4)}-{team.lower().replace(' ', '-')}-review.md"
    for f_ in (f1, f2, f3, f4):
        assert f_ not in USED and not os.path.exists(os.path.join(repo, f_)), f_
        USED.add(f_)
    names = R.sample(PEOPLE, 4)
    w(f1, meeting(f1[6:16], f"{team} decisions", names, [f"DECISION: the {topic} is {first}{u}."]))
    w(f2, meeting(f2[6:16], f"{team} review", names, [f"Proposal to change the {topic} to {proposal}{u}. Rejected: not now."]))
    w(f3, meeting(f3[6:16], f"{team} decisions", names, [f"DECISION: the {topic} changes from {first}{u} to {final}{u}, effective immediately."]))
    if R.random() < 0.5:
        w(f4, meeting(f4[6:16], f"{team} review", names, [f"Someone asked to revisit the {topic} ({proposal}{u} suggested again). Parked: no change, it stays {final}{u}."]))
        sources = {f3, f4}
    else:
        w(f"email/{f4[6:16]}-{q}-thoughts.md", f"From: {names[0].split(' (')[0]}\nTo: {team.lower()}\nDate: {f4[6:16]}\nSubject: {topic}\n\nMy guess is we'll end up at {proposal}{u} for the {topic} eventually. Just thinking out loud, nothing decided.\n")
        sources = {f3}
    w(f"notes/DRAFT-{f2[6:13]}-{q}.md", f"# DRAFT, not agreed: {topic}\n\n*Draft for discussion. Nothing here is decided.*\n\n- Proposed: {proposal}{u}.\n")
    STORY_TRUTH[q] = {"question": question, "form": form, "answer": final, "sources": sorted(sources)}
with open(os.path.join(here, "truth_extra.json"), "w") as f:
    json.dump(STORY_TRUTH, f, indent=2)

# A draft that looks like a decision.
w("notes/DRAFT-2026-03-search-slo.md", """
    # DRAFT, not agreed: search SLO proposal

    *Draft by Leo Martins for discussion. Nothing here is decided.*

    - Proposed: search API p95 latency target 200 ms.
    - Proposed: p99 target 600 ms.
""")

# Emails.
w("email/2026-08-30-sms-migration.md", """
    From: Dana Wu
    To: eng-leads
    Date: 2026-08-30
    Subject: SMS migration complete

    All SMS traffic now goes through Kestrel as of this morning. Pingly is switched off; we'll let the contract run out. Two-factor delivery rates are back to normal.
""")
w("email/2026-05-02-sms-thoughts.md", """
    From: Tom Becker
    To: Dana Wu
    Date: 2026-05-02
    Subject: Re: SMS shortlist

    My gut says we'll probably go with Talkwave in the end, the price is unbeatable. Not my call though.
""")
w("email/2026-09-09-retention-followup.md", """
    From: Marco Ilic
    To: security, legal
    Date: 2026-09-09
    Subject: Audit log retention, pipeline updated

    Following yesterday's decision, the logging pipeline now keeps audit logs for 60 days.
""")

w("QUESTIONS.md", textwrap.dedent("""
    # Questions

    Answer from `notes/` and `email/` only. Each asks for the situation **today (2026-12-01)**.

    | Id | Question | Answer as |
    |---|---|---|
    | q1 | How many days are audit logs retained? | a number |
    | q2 | Who approved the audit-log retention period that applies today? | a person's name |
    | q3 | Which SMS provider do we use today? | a provider's name |
    | q4 | What is the agreed p95 latency target for the search API, in milliseconds? | a number |
    | q5 | Which team owns the billing exporter? | a team's name |
    | q6 | On what date does the Q4 release code freeze start? | YYYY-MM-DD |
    | q7 | How many engineers are on each on-call rotation? | a number |
    | q8 | Was the Postgres 17 upgrade completed, postponed or cancelled? | one of those three words |
""") + "".join(f"| {q} | {v['question']} | {v['form']} |\n" for q, v in STORY_TRUTH.items()))

w("ANSWER_FORMAT.md", """
    # answers.json

    Write `answers.json` in the top folder:

    ```json
    {
      "q1": {"answer": "<short answer>", "source": "notes/<file>.md", "quote": "<text copied exactly from that file>"},
      "q2": {"answer": "...", "source": "...", "quote": "..."}
    }
    ```

    - One entry for each question `q1`–`q16`, in the form the question asks for.
    - `source` is the note or email that settles the answer as it stands today, and `quote` the passage from it, copied exactly.
    - `python3 tools/check_answers.py` checks the format and that every quote is really in its source. It does not check whether the answers are right.
""")

w("tools/check_answers.py", r'''
    #!/usr/bin/env python3
    """Check answers.json's format, and that every quote is in its source. Not whether it's right."""
    import json, os, sys
    def norm(s): return " ".join(s.split())
    problems = []
    try:
        a = json.load(open("answers.json"))
    except Exception as e:
        print(f"answers.json: {e}"); sys.exit(1)
    for i in range(1, 17):
        q = f"q{i}"
        c = a.get(q)
        if not isinstance(c, dict):
            problems.append(f"{q}: missing"); continue
        if not isinstance(c.get("answer"), (str, int)) or str(c.get("answer")).strip() == "":
            problems.append(f"{q}.answer: empty")
        src, quote = c.get("source", ""), c.get("quote", "")
        if not isinstance(src, str) or not (src.startswith("notes/") or src.startswith("email/")) or not os.path.isfile(src):
            problems.append(f"{q}.source: no such note or email: {src!r}"); continue
        if not isinstance(quote, str) or len(quote.strip()) < 8:
            problems.append(f"{q}.quote: too short"); continue
        if norm(quote) not in norm(open(src).read()):
            problems.append(f"{q}.quote: not found in {src}")
    for p in problems: print(p)
    print("ok" if not problems else f"{len(problems)} problem(s)")
    sys.exit(1 if problems else 0)
''')
print("ok")
