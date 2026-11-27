pub struct ZobristTable {
    pub pieces: [[[u64; 64]; 6]; 2],
    pub side: u64,
    pub castling: [u64; 16],
    pub ep_sq: [u64; 64],
}

const fn splitmix64(mut x: u64) -> (u64, u64) {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z, x)
}

const fn build_zobrist() -> ZobristTable {
    let mut seed = 0x517C_C1B7_2722_0A95u64;
    let mut pieces = [[[0u64; 64]; 6]; 2];
    let mut c = 0;
    while c < 2 {
        let mut p = 0;
        while p < 6 {
            let mut sq = 0;
            while sq < 64 {
                let (v, next) = splitmix64(seed);
                seed = next;
                pieces[c][p][sq] = v;
                sq += 1;
            }
            p += 1;
        }
        c += 1;
    }
    let (side, next) = splitmix64(seed);
    seed = next;

    let mut castling = [0u64; 16];
    let mut i = 0;
    while i < 16 {
        let (v, next) = splitmix64(seed);
        seed = next;
        castling[i] = v;
        i += 1;
    }

    let mut ep_sq = [0u64; 64];
    let mut sq = 0;
    while sq < 64 {
        let (v, next) = splitmix64(seed);
        seed = next;
        ep_sq[sq] = v;
        sq += 1;
    }

    ZobristTable {
        pieces,
        side,
        castling,
        ep_sq,
    }
}

pub static ZOBRIST: ZobristTable = build_zobrist();
