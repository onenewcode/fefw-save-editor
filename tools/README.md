# UI Test Runner (`tools/run_agent.py`)

External desktop UI test runner and visual oracle for `fefw-ui`.

## Setup

```bash
cd tools && uv sync
```

Headless Linux environments require Xvfb and ImageMagick:
```bash
sudo apt-get install -y xvfb xdotool x11-utils imagemagick
```

## Usage

```bash
uv run python run_agent.py [--mode <mode>] [options]
```

### Modes

| Mode | Description | Typical Use |
| :--- | :--- | :--- |
| `full-audit` *(default)* | 10-phase end-to-end domain feature audit | Comprehensive feature verification |
| `visual-audit` | Evaluates contrast, layout, and rendering on captured frames | Visual design & WCAG compliance check |
| `self-test` | Fast (~2s) probe connection and synthetic input health check | Sanity check before longer runs |
| `explore` | Multi-step randomized stress testing (`--max-steps`) | Robustness & crash resistance |

### Options

| Flag | Default | Description |
| :--- | :--- | :--- |
| `--mode` | `full-audit` | Test execution mode |
| `--app-bin` | `../target/debug/fefw-ui` | Path to `fefw-ui` executable |
| `--max-steps` | `15` | Step count for `explore` mode |
| `--force-mock` | `false` | Use in-memory mock probe (for display-less environments) |
| `--output-report` | `None` | Custom path for JSON audit trace output |

## Output Artifacts

Test runs save reports and screenshots to `target/test-reports/`:

- `full_feature_audit.json`: Step timestamps, execution latencies, and process logs.
- `ui_rationality_report.json`: Per-frame quality scores, contrast ratios, and oracle verdicts.
- `snapshots/*.png`: Captured full-resolution application window frames.
