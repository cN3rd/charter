# Evaluations

Recorded results, not current-release guarantees or a queue of unrun spikes. Read these when
reconsidering the corresponding design or comparing a new measurement with an old one.

- [Editing and rendering](performance-targets.md) — repeatable headless CPU timings and a
  historical spectrogram-rendering result; neither establishes low-end GPU performance
- [Time stretch](time-stretch.md) — throughput, seek latency, pitch, gain and batch-render cost
  from the streaming-stretcher evaluation
- [Development linking](dependency-dylib.md) — synthetic static/dylib comparisons, an
  overlapping-wrapper failure and the separate workspace debug-information measurement

Timing accuracy and port parity have their own records beside the decisions they inform:
[Automatic timing](../../autotiming.md#how-well-it-does) and
[Timingator integration and evaluation](../../mapperatorinator.md).
