# smix-timing

Where one smix process spends its time. Set `SMIX_TIMING=1` and every smix
command prints, on stderr, one line per timed span — device resolution,
ledger reads, each host tool it ran, each request to the runner, and the
phases of each step — followed by the total and the time no span covered:

```text
timing:      0 ms     41 ms  resolve device
timing:      3 ms     38 ms  spawn xcrun simctl list devices -j
timing:     44 ms    212 ms  http POST /tap-at-norm-coord
timing: total 263 ms, untracked 7 ms
```

Columns are the span's start, counted from the start of the process, and its
length. Spans may nest or overlap; `untracked` is the part of the total that
no span covers. When `SMIX_TIMING` is unset nothing is recorded.
