# Linux native-agent port

## Desktop app

OpenVape's desktop client uses GTK 4 and libadwaita. Build and run it with:

```sh
cd gui
cargo run --release
```

The window lists running Minecraft clients, shows injection progress, provides
searchable activity, and keeps service, injection, and appearance controls in
Settings. It follows the desktop color scheme by default. The existing
`openvape --list`, `--inject`, and `--wrap` commands use the same backend.

The Linux build uses HotSpot's supported Attach API rather than remote
`ptrace`/`dlopen` injection.  Its native library exports `Agent_OnAttach`,
initializes JVMTI, adds the payload JAR to the Minecraft class-loader search,
registers the bridge methods and calls `NativeBridge.start()`.

## Build

The wrapper distribution checksum is pinned in
`gradle/wrapper/gradle-wrapper.properties`; dependency artifact hashes are
checked by `gradle/verification-metadata.xml`. After the audited cache has
been prepared, build and run the benign attach smoke test with:

```sh
./gradlew --offline --dependency-verification strict \
  prepareInjectionBundle linuxAgentSmokeTest \
  -PnativeJavaHome=/usr/lib/jvm/java-17-openjdk
```

Linux outputs are placed in `build/injection/`:

- `libVape421Native.so`
- `Vape421LinuxInjector.jar`
- `Vape421Payload.jar`
- `README.md`

## Attach

The injector, target JVM, native library and payload must be visible in the
same user, PID and mount namespaces:

```sh
java --add-modules jdk.attach \
  -jar Vape421LinuxInjector.jar \
  <pid> ./libVape421Native.so ./Vape421Payload.jar
```

The target can reject this operation when it was started with
`-XX:+DisableAttachMechanism` or `-XX:-EnableDynamicAgentLoading`.
JDK 21
also emits the standard dynamic-agent warning unless the target explicitly
allows it.

### Lunar Client 3.8 disabled Attach by default

Lunar Client 3.7 and 3.8 launch the game JVM with
`-XX:+DisableAttachMechanism`, and additionally export
`_JAVA_OPTIONS`, `JAVA_TOOL_OPTIONS` and `JDK_JAVA_OPTIONS` with the same
value, whenever their own `settings.enableAttach` store entry is false. The 3.8
launcher rewrites `launcher.json` during its settings migration (`migrations:
3.8.4-ow`) and a migrated profile no longer contains that entry, so the flag is
applied again and every Attach-based injection fails with
`AttachNotSupportedException: The VM does not support the attach mechanism`.

Restore the flag once and relaunch the game:

```sh
./tools/lunar-attach.sh            # or: openvape --lunar-attach
./tools/lunar-attach.sh --check    # report without changing anything
./tools/lunar-attach.sh --off      # undo
```

The GUI offers the same repair on the client card whenever a selected Lunar
process reports a disabled Attach API. The helper edits only that one JSON
member, keeps `~/.lunarclient/settings/launcher.json.openvape-backup`, and asks
you to quit the launcher first so it cannot rewrite the file.

Lunar Client 3.8 also spawns the game detached by default
(`detach-game-process: true`) and with its own `ichor`/`genesis` class loader
instead of Fabric. The native bootstrap appends the payload to that loader's
URL search and verifies that the loader resolves `gg.vape.runtime.NativeBridge`
before starting the bridge; the bootstrap log names the loader it used, e.g.
`appended product JAR to com.moonsworth.lunar.genesis...  URL search`.

On Lunar profiles that run the game in its named namespace (for example
1.21.0), the Genesis class loader's resource stream for
`net/minecraft/client/DeltaTracker.class` still carries the lunar obfuscated
internal name (`fgf`). Javassist then fails with
`cannot find net.minecraft.client.DeltaTracker: fgf found in ...` while a
mapping task is compiling its inserted callback. `BytecodeClassPool` now
detects that class-file name mismatch and retries through
`MappingClassBytecodeResolver`, which reads the class file the JVM actually
defined (via JVMTI `RetransformClasses`) and whose internal name matches the
runtime class name.

For an already-running x86_64 target that has disabled Attach, the bundle also
contains a native `ptrace`/`dlopen` injector:

```sh
./tools/inject.sh --force <pid>
```

Force mode loads `libVape421Native.so` without using HotSpot's Attach Listener,
then starts the payload through `JNI_GetCreatedJavaVMs`. It does not change the
target's JVM arguments. Linux Yama commonly requires `sudo` or
`CAP_SYS_PTRACE`; do not weaken the global `ptrace_scope` setting. Force mode
currently supports x86_64 only.

When Yama denies the unprivileged attempt, rerun the same explicit target as:

```sh
sudo ./tools/inject.sh --force <pid>
```

Native bootstrap and Java initialization progress is written to
`~/.local/state/vape4linux/injection/vape421-native-<pid>.log`. A completed force injection contains
`FORCE_BOOTSTRAP_SUCCESS`.

The helper copies the native library to a content-addressed immutable filename
under `~/.local/state/vape4linux/injection/` before loading it. Rebuilding the project can
therefore no longer overwrite a library mapped by a running game.

For the FjordLauncher Java runtime, list JVMs and then inject a selected PID:

```sh
/home/melaton/.local/share/FjordLauncher/java/java-runtime-delta/bin/jcmd -l
./tools/inject.sh <pid>
```

The helper deliberately does not print the target command line, which may
contain launcher credentials. The loaded agent and payload inherit every
permission held by the target JVM.

### Automatic PrismLauncher/FjordLauncher sessions

OpenVape can own the complete game session when configured as the instance's
wrapper command. Build the native launcher, then open **Edit Instance →
Settings → Custom Commands**, enable the instance-specific commands, and set
**Wrapper command** to the absolute path of the binary followed by `--wrap`:

```text
/absolute/path/to/gui/target/release/openvape --wrap
```

Prism/Fjord appends its original Java command automatically. OpenVape starts
and verifies VapeService, launches that command unchanged, injects into the
new game JVM, and waits for the game. When the game exits, it stops only the
VapeService process that this session started and returns the game's exit code
to the launcher. If a healthy compatible service was already running,
OpenVape reuses it and leaves it running. The GUI's **Force attach** setting is
also honored by wrapper sessions.

Minecraft 26.2 and 26.3 are injected after the first world finishes loading,
rather than at the first appearance of the Java process. This avoids initializing Vape
while Minecraft's item components and registries are still unbound.

Do not duplicate this with pre-launch or post-exit commands. Start the GUI once
before the first wrapped launch if VapeService has not been built yet.

## Wayland input boundary

`PlatformInputBridge` accepts GLFW key, character, mouse, scroll and focus
callbacks and normalizes them into the client's internal input state.  The
POSIX native bridge never searches for desktop windows, subclasses a native
window procedure, or injects compositor-wide input.

Modern LWJGL3 targets still need their Minecraft/GLFW callback registration
hooked to these entry points. `GlfwWaylandInputHook` does this for the tested
Minecraft 1.21.11 Fabric intermediary runtime on its Render thread. It chains
the original key, character, mouse-button, cursor, scroll and focus callbacks
before updating the client input state. LWJGL2 Minecraft versions remain
XWayland-only; the injected agent cannot turn an X11 game window into a native
Wayland surface.
