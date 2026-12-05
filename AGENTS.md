# Notes for AI assistants working on Shackline

Read first:

1. `SHACKLINE-PROJECT-SPEC.md`: what is built, the protocol as used, what has and has not been seen on the real network.
2. `SHACKLINE-PROJECT-MEMORY.md`, if present (the owner's private working notes; not in the repository): history, decisions, preferences, how to build and test on this PC.
3. `SHACKLINE-PLAN.md` and `SHACKLINE-CODEC-STUDY.md`.

Rules:

- Never write a network password into source, documents, notes or logs.
- ETSI's codec stays outside the project. Never copy it in, and never share or commit it, as source or built. Releases are made only with `tools/package-release.ps1`, which leaves it out, and are published only when the owner says so.
- The app is named Shackline. "TetraX" is the name of someone else's network: use it only to mean that network.
- Releases are signed with the key in `.shackline\signing` in the owner's user folder. Never commit, copy or print it, and never make a new one: copies already out trust only this one. Never weaken the signature check in the updater.
- Keep TLS certificate checking on. The one exception, accepted by the owner on 5 December: a Google Cast device on the local network, whose self-made certificate cannot be checked (`engine/src/cast/device.rs`). Do not widen it, and send nothing secret over it.
- Nothing may be transmitted without an explicit user action. New transmit features are tried on the parrot (9990) first.
- Keep personal data (IDs and callsigns of real people, recordings, logs) out of the repository.
- A pass against the stand-in server in `tests` is not proof that something works on TetraX. Say which is which.
