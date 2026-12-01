# Engineering findings

These case studies trace an observed behavior from the question that prompted the test to the evidence that explains the result.

[When identical bytes leave a database handle stale](stale-backing-resource.md) follows a RustEditor experiment in which an open Tosumu database lost its backing resource version. The test identifies which layer detected the change and what happened on the next write.
