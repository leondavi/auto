# leaderboard

Weekly club leaderboard.

    sh bin/leaderboard.sh [results-dir]     # default: results/

Each file in the results folder holds one game's points, one `Name: points`
line per player. The leaderboard adds up every player's points across all
games and prints them from most to fewest points.

`sh repro.sh` prints this week's leaderboard.
