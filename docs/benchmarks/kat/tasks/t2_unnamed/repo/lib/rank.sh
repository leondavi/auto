#!/bin/sh
# Order players by points, most first; ties keep alphabetical order.
sort -k2,2nr -k1,1
