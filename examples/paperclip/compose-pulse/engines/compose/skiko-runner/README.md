# Real Headless Jetpack Compose Desktop (Skiko) Runner

This standalone Gradle/Kotlin project compiles a real headless **Jetpack Compose + Material 3 + Skiko (Skia)** surface runner speaking `fourthplaces/shared`'s 12-byte binary WebSocket protocol (`0x02` lossless PNG + `rects` + bidirectional pointer/resize/colorScheme/restoreState).

## Build Once (Requires JDK 17+ & Gradle)

```sh
cd examples/paperclip/compose-pulse/engines/compose/skiko-runner
gradle fatJar
```

Once `build/libs/dotwork-compose-skiko-runner.jar` exists (and `java` is on `PATH`), `engines/compose/runner.mjs` automatically launches the real JVM/Skiko Compose renderer instead of the zero-JDK fallback.
