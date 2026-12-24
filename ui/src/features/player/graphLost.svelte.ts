// V118-23 Linux: how often this window's boost graph died with the sound server. A video that was in
// it can never enter another one, so the players take a new video element ({#key}), which starts the
// stream afresh, as L149 does anyway.
// V118-66 Windows: also when the sound output stopped under captured players (captions/output.ts).
export const graphLost = $state({ times: 0 });
