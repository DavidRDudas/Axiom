# Limits of the alpha

- **Geometry.** Axiom is a triangle-mesh modeler. Curved profiles are tessellated. Near-coincident faces, thin walls, very different length scales and repeated cuts can cause numerical problems. Inspect reported failures and work limits. Mesh conversion can lose feature identity.
- **Constraints.** Named mates and clearance rules cover supported relationships. Solver convergence alone says nothing about unqueried part pairs, wall strength or physical feasibility. Check optional contact coverage. Weighted objectives can retain residuals.
- **Rendering and export.** Interactive preview needs a suitable GPU and desktop session. CPU and GPU sampling can produce different pixels. Viewer support for glass, animation, material extensions and collision metadata varies. GLB uses lower position precision than the internal solver.
- **Game and motion.** A sampled mesh error or clearance is evidence at tested points. It does not bound every point on every trajectory. Distinguish discrete samples, swept tests and analytic collisions. Editor playback does not qualify a model for service.
- **Inverse modeling.** Supported fixtures assume specific shape families and registration information. Missing views, ambiguous regions and occlusion can lead to wrong fits or an explicit refusal.
- **Mechanical experiments.** Changing supports, controller settings or installation conditions can invalidate predictions. A held rotor study missed all ten measured interior maxima. Do not rely on this software for engineering approval, selecting operating limits or authorizing manufacture.
- **Deployment.** The Studio alpha is an unsigned Windows x64 package. Use trusted local input. The MCP server uses local stdio and finite session and payload budgets. GPU availability and behavior on other machines remain unverified. No stable API or file-format compatibility guarantee is offered for this alpha.

[Verification and measurement scope](BENCHMARKS.md) · [Studio controls and limits](studio/README.md#scope)
