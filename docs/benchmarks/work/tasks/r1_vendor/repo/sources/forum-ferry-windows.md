# Forum: "ferry 4.0 won't install on our Windows workers"

**dkowal** (2026-07-02): After upgrading to ferry 4.0 our Windows Server 2022 workers fail at import. Anyone else?

**ferry-maintainer** (2026-07-02): Yes, that's expected: Windows support ended with 4.0, as the changelog says. If you need Windows, stay on 3.9.x, which gets no new features.

**amir.h** (2026-07-03): Pinned 3.9.4 for now. A shame, the website still says it runs everywhere.

**dkowal** (2026-07-03): Thanks. We'll move those workers to Linux.
