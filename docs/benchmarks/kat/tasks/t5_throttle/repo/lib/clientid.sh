# The limiter's bucket for a client id. Ids are case-insensitive, and some
# SDKs append a release suffix after a dash ("mobile-ios" -> "mobile"), which
# must not count as a separate client.
bucket_of() {
  id=$(printf '%s' "$1" | tr 'A-Z' 'a-z')
  printf '%s' "${id%%-*}"
}
