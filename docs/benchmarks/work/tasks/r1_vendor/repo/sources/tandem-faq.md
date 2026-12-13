# tandem FAQ

*Last updated 2025-03-04.*

**How large can a message be?**
Messages are limited to 512 KB.

**Does tandem collect telemetry?**
Yes: anonymous usage pings are on by default, to help us prioritise. Set TANDEM_NO_TELEMETRY=1 to turn them off.

**Can I run several workers per host?**
Yes, set `consumer.concurrency` or start several processes.

**Does tandem support scheduled jobs?**
Yes, see `scheduler.*` in the configuration reference.
