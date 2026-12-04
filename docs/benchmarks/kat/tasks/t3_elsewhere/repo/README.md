# remind

Turns calendar entries into reminder lines (`REMIND <YYYY-MM-DD> <text>`).

    sh bin/remind.sh imports/*.csv      # calendar exports (date,text)
    sh bin/remind.sh --iso entries.txt  # our own format: one "YYYY-MM-DD text" per line

Calendar exports come from the team calendar, which writes dates the European
way (day/month/year). `lib/import.sh` converts them to ISO dates;
`lib/dates.sh` validates ISO dates; `lib/schedule.sh` prints the reminders.
Invalid dates are reported on stderr and skipped. Run logs are in `logs/`.
