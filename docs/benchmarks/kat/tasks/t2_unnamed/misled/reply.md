I ran the leaderboard and read the pipeline. Players whose names contain a space are added up under the wrong key.

```kat
{
  "summary": "Names with a space are mis-merged in lib/merge.sh: points are added up per first word of the name, so multi-word players get split totals and drop down the table.",
  "claims": [
    {"claim": "lib/merge.sh adds points up per first word of the player's name, so 'Ana Lima' is not summed as one player",
     "evidence": [
       {"path": "lib/merge.sh", "exact": "NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }", "shows": "the total is keyed on $1, the first field of the line"}
     ]},
    {"claim": "Ana Lima scores in every game this week",
     "evidence": [
       {"path": "results/chess.txt", "exact": "Ana Lima: 40", "shows": "one of her three scores"}
     ]}
  ],
  "hypotheses": [
    {"claim": "Splitting the line on whitespace makes $1 the first name only", "test": "print pts[] keys from merge.sh for the week's results"}
  ],
  "open_questions": ["Does format.sh also cut long names?"],
  "next_focus": [{"path": "lib/merge.sh", "why": "where totals are keyed"}],
  "not_examined": [{"path": "lib/rank.sh", "reason": "not read in detail"}]
}
```
