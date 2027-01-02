# JVM guest checks

Run the two jobs in the Independent JVM guest checks workflow. The Java job compiles the restricted durable Counter to JVM bytecode and invokes its transition from Rust with just the emitted class on the classpath. The Graal job evaluates the same positive numeric cases through the checked Truffle path. Only the Java job exercises the guarded actor, read operation and invalid transitions. This does not establish network interoperability, general actor parity or Native Image coverage.

The harness runs from each clean compiler checkout after the Maven build. Each job gets its own source revision and fresh target/backend-output directory.
