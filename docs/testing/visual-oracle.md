# Visual Rationality Oracle Specification

The `VisualOracle` performs automated quality, layout stability, and accessibility audits on desktop application frames captured during testing.

## 1. Quality Metrics & Heuristics

| Metric | Formulation | Threshold | Purpose |
| :--- | :--- | :--- | :--- |
| **Render Integrity** | Variance $\sigma^2$ & Shannon entropy $H = -\sum p_i \log_2 p_i$ | $\sigma^2 > 100$, $H > 2.0$ | Detects blank, solid black, or stalled frames (e.g. paint starvation) |
| **Geometry** | Canvas dimension matching | Exactly $1280 \times 840$ | Guarantees standard desktop aspect ratio and baseline window proportions |
| **WCAG 2.1 Contrast** | Relative luminance ratio $\frac{L_1 + 0.05}{L_2 + 0.05}$ | Ratio $\ge 4.5:1$ (AAA target) | Ensures text and interactive elements satisfy accessibility contrast |
| **Edge Density** | Normalized Sobel edge filter density $\rho_{edge}$ | $0.005 \le \rho_{edge} \le 0.40$ | Identifies missing view content (underflow) or visual clutter (overflow) |
| **Transition Invariant** | Cryptographic SHA-256 frame hash comparison | Distinct hash across views | Verifies that navigation actions trigger genuine visual view transitions |

## 2. Rationality Scoring & Classification

Each audited frame receives a composite score ($0.0 \dots 100.0\%$) computed from weighted metric dimensions:
- Entropy & variance integrity: $30\%$
- Edge density distribution: $20\%$
- WCAG luminance contrast: $30\%$
- Geometry adherence: $20\%$

A frame is classified as `RATIONAL` when its composite score reaches $\ge 70.0\%$ and zero critical failures (such as blank canvas or contrast $< 3:1$) are observed.
