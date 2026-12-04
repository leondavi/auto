# Remove carriage returns, header lines and blank lines.
{ sub(/\r$/, "") }
/^id;date;payee;amount$/ { next }
/^[ \t]*$/ { next }
{ print }
