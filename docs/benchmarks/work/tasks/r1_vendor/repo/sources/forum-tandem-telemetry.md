# Forum: "tandem sends usage pings?!"

**lena_ops** (2025-02-11): Our egress firewall flagged tandem workers calling home. Is that telemetry on by default??

**tandem-dev** (2025-02-11): It is, for now. Set TANDEM_NO_TELEMETRY=1. We hear you, and we're discussing making it opt-in.

**lena_ops** (2025-02-12): Please do. Some of us can't have anything calling out.
