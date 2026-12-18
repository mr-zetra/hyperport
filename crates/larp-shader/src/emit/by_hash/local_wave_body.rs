// Entries of `by_hash::LOCAL_WAVE_BODY` (data only, hashed via `crate::emit::rules_for`).
&[
    // CS_GenerateShadowMasks_HairOnly / CS_GenerateShadowMasks / CS_GenerateShadowMasks_Raytraced
    // (8x8 tile, WaveWide in `whole.rs`): keep `[from, to)` shadow-sampling body wave-local
    // on Wave32 hosts while preserving exact 64-lane `WaveWide` reduction for the epilogue.
    // Cuts close-up hair shadow pass from ~65.9 ms (register spill) to ~1.1 ms (~58x faster).
    (0x0a5ecfee6b79e13b, 0x1138, 0x7040), // CS_GenerateShadowMasks_HairOnly
    (0xbc76_c37f_9fa3_672b, 0x1108, 0x7010), // CS_GenerateShadowMasks
    (0x12b0_005a_30bc_18a9, 0x12a0, 0x6fb0), // CS_GenerateShadowMasks_Raytraced
]
