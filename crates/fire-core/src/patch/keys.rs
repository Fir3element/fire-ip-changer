//! Constants that identify what to patch in a Tibia client. The CipSoft keys, hostnames and code signatures
//! were taken from the official clients; the OpenTibia key is the public key OT servers use.

/// The three public RSA keys CipSoft shipped in classic clients, as the decimal strings the clients embed.
pub const CIPSOFT_RSA_KEYS: [&str; 3] = [
    concat!(
        "132127743205872284062295099082293384952776326496165507967876361843343953435544496682053323",
        "833394351797728954155097012103928360786959821132214473291575712138800495033169914814069637",
        "740318278150290733684032524174782740134357629699062987023311132821016569775488792221429527",
        "047321331896351555606801473202394175817",
    ),
    concat!(
        "124710459426827943004376449897985582167801707960697037164044904862948569380850421396904597",
        "686953877022394604239428185498284169068581802277612081027966724336319448537811441719076484",
        "340922854929273517308661370727105382899118999403808045846444647284499123164879035103627004",
        "668521005328367415259939915284902061793",
    ),
    concat!(
        "142996239624163995200701773828988955507954033454661532174705160829347375827760388829672133",
        "862046006741453928458538592179906264509724520840657286865659265687630979195970404721891201",
        "847792002125535401292779123937207447574596692788513647179235335529307251350570728407373705",
        "564708871762033017096809910315212883967",
    ),
];

/// The OpenTibia RSA modulus, decimal (classic clients).
pub const OT_RSA_DECIMAL: &str = concat!(
    "109120132967399429278860960508995541528237502902798129123468757937266291492576446330739696",
    "001110603907230888610072655818825358503429057592827629436413108566029093628212635953836686",
    "562675849720620786279431090218017681061521755056710823876476444260558147179707119674283982",
    "419152118103759076030616683978566631413",
);

/// Login servers that classic clients before 10.11 keep as fixed-size records in `.data`.
pub const CIPSOFT_HOSTNAMES: [&str; 16] = [
    "login01.tibia.com",
    "login02.tibia.com",
    "login03.tibia.com",
    "login04.tibia.com",
    "login05.tibia.com",
    "tibia01.cipsoft.com",
    "tibia02.cipsoft.com",
    "tibia03.cipsoft.com",
    "tibia04.cipsoft.com",
    "tibia05.cipsoft.com",
    "test.tibia.com",
    "test.cipsoft.com",
    "tibia2.cipsoft.com",
    "tibia1.cipsoft.com",
    "server.tibia.com",
    "server2.tibia.com",
];

/// A `.data` login record is `{ char host[100]; u16 port; ... }`.
pub const RECORD_HOST_SIZE: usize = 100;

/// A code signature: `mask` has `x` where `bytes` must match and `?` where any byte is allowed.
pub struct Signature {
    pub bytes: &'static [u8],
    pub mask: &'static [u8],
}

/// Clients from 10.11 keep their login servers in a `std::vector`. The code that walks it embeds the
/// vector's end and begin pointers at these offsets from the signature match.
pub const VECTOR_END_OPERAND: usize = 19;
pub const VECTOR_BEGIN_OPERAND: usize = 27;

pub struct LoginVector {
    pub signature: Signature,
    pub entry_size: u64,
    pub port_offset: u64,
}

/// 10.11 to 10.4x: 56-byte entries, port at +48.
pub const LOGIN_VECTOR_1011: LoginVector = LoginVector {
    signature: Signature {
        bytes: b"\x75\x5A\x68\x00\x04\x00\x00\xE8\x85\x3F\x07\x00\x83\xC4\x04\x8B\xF0\x8B\x3D\xE0\x02\x3F\x01\x8B\xCF\x2B\x0D\xDC\x02\x3F\x01\xB8\x93\x24\x49\x92\xF7\xE9\x03\xD1\xC1\xFA\x05\x8B\xC2\xC1\xE8\x1F\x03\xC2\x74\x0A\x8B\x47\xFC\xEB\x07\x83\xC0\x38\xEB\xA9",
        mask: b"x?xxxxxx????xxxxxxx????xxxx????xxxxxxxxxxxxxxxxxxxx?xxxx?xxxx?",
    },
    entry_size: 56,
    port_offset: 48,
};

/// 10.50 and later classic clients: 48-byte entries, port at +40.
pub const LOGIN_VECTOR_1050: LoginVector = LoginVector {
    signature: Signature {
        bytes: b"\x75\x5A\x68\x00\x04\x00\x00\xE8\x85\x3F\x07\x00\x83\xC4\x04\x8B\xF0\x8B\x3D\xE0\x02\x3F\x01\x8B\xCF\x2B\x0D\xDC\x02\x3F\x01\xB8\xAB\xAA\xAA\x2A\xF7\xE9\xC1\xFA\x03\x8B\xC2\xC1\xE8\x1F\x03\xC2\x74\x05\x8B\x57\xFC\xEB\x02",
        mask: b"x?xxxxxx????xxxxxxx????xxxx????xxxxxxxxxxxxxxxxxx?xxxx?",
    },
    entry_size: 48,
    port_offset: 40,
};

/// Single-instance checks. Writing `JUMP_SHORT` at `offset` from the match turns the `jnz` that guards
/// them into a `jmp`, so a second client can start.
pub struct SingleInstanceCheck {
    pub signature: Signature,
    pub offset: u64,
}

pub const SINGLE_INSTANCE_CHECKS: [SingleInstanceCheck; 3] = [
    SingleInstanceCheck {
        signature: Signature {
            bytes: b"\x80\xBD\x70\xF4\xFF\xFF\x00\x75\x40\x68\xD4\x77\x70\x00\x6A\x00\x6A\x00\xFF\x15\x0C\x42\x6C\x00\x8B\x3D\xF4\x41\x6C\x00\xFF\xD7\x3D\xB7\x00\x00\x00\x74\x07\xFF\xD7\x83\xF8\x05\x75\x1B",
            mask: b"x?????xx?x????xxxxx?????x?????xxxxxxxx?xxxxxx?",
        },
        offset: 7,
    },
    SingleInstanceCheck {
        signature: Signature {
            bytes: b"\x8A\x45\xE7\x84\xC0\x75\x52\x68\x3C\x04\x5D\x00\x6A\x00\x6A\x00\xFF\x15\xE4\xA2\x5B\x00\x89\x45\x98\x8B\x3D\x38\xA2\x5B\x00\xFF\xD7\x3D\xB7\x00\x00\x00\x74\x0B\xFF\xD7\x83\xF8\x05\x74\x04",
            mask: b"x??xxx?x????xxxxx?????x??x?????xxxxxxxx?xxxxxx?",
        },
        offset: 5,
    },
    SingleInstanceCheck {
        signature: Signature {
            bytes: b"\x8A\x45\xEB\x84\xC0\x75\x5F\x6A\x00\x68\x30\xDB\x44\x00\xC7\x05\xF0\x45\x5F\x00\x00\x00\x00\x00\xFF\x15\x74\xE4\x47\x00\xA1\xF0\x45\x5F\x00\x85\xC0\x75\x2C\x6A\x30\x68\xB4\xDA\x48\x00\x68\x2C\xED\x48\x00\x6A\x00\xFF\x15\x84\xE4\x47\x00",
            mask: b"x??xxx?xxx????x????xxxxxx?????x????xxx?xxx????x????xxx?????",
        },
        offset: 5,
    },
];

pub const JUMP_SHORT: u8 = 0xEB;

/// The OpenTibia RSA modulus as 256 uppercase hex digits (Tibia 11+ clients). Same key as
/// [`OT_RSA_DECIMAL`].
pub const OT_RSA_HEX: &str = concat!(
    "9B646903B45B07AC956568D87353BD7165139DD7940703B03E6DD079399661B4A837AA60561D7CCB9452FA0080594909",
    "882AB5BCA58A1A1B35F8B1059B72B1212611C6152AD3DBB3CFBEE7ADC142A75D3D75971509C321C5C24A5BD51FD460F0",
    "1B4E15BEB0DE1930528A5D3F15C1E3CBF5C401D6777E10ACAAB33DBE8D5B7FF5",
);
