//! The data store a profile's views share. WebKit on macOS keeps site data where it decides,
//! under ~/Library/WebKit, and tells stores apart only by a UUID; the UUID is made from the
//! profile's data folder, so each profile always gets its own store and no other.

use std::path::Path;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_foundation::NSUUID;
use objc2_web_kit::WKWebsiteDataStore;

const FNV_OFFSET_BASIS: u128 = 0x6c62272e07bb014262b821756295c58d;
const FNV_PRIME: u128 = 0x0000000001000000000000000000013b;
/// RFC 9562's version 8, a UUID whose bits the maker chose, in byte 6's high half.
const VERSION_8: u8 = 0x80;
/// The RFC's variant, the two high bits of byte 8.
const RFC_VARIANT: u8 = 0x80;

pub(super) fn for_profile(
    data_directory: &Path,
    mtm: MainThreadMarker,
) -> Retained<WKWebsiteDataStore> {
    let identifier = NSUUID::from_bytes(identifier(data_directory));
    // SAFETY: the identifier is never all zeros, which is the one value WebKit refuses.
    unsafe { WKWebsiteDataStore::dataStoreForIdentifier(&identifier, mtm) }
}

/// 128-bit FNV-1a of the path's bytes, marked as a version 8 UUID.
fn identifier(data_directory: &Path) -> [u8; 16] {
    let hash = data_directory
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(FNV_OFFSET_BASIS, |hash, byte| {
            (hash ^ u128::from(*byte)).wrapping_mul(FNV_PRIME)
        });
    let mut bytes = hash.to_be_bytes();
    bytes[6] = (bytes[6] & 0x0f) | VERSION_8;
    bytes[8] = (bytes[8] & 0x3f) | RFC_VARIANT;
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_always_gets_the_same_identifier() {
        let folder = Path::new("/Users/someone/Library/Application Support/Browser");
        assert_eq!(identifier(folder), identifier(folder));
    }

    #[test]
    fn profiles_get_identifiers_of_their_own() {
        let user = identifier(Path::new(
            "/Users/someone/Library/Application Support/Browser",
        ));
        let test = identifier(Path::new("/tmp/profile/data"));
        assert_ne!(user, test);
    }

    #[test]
    fn the_identifier_is_a_version_8_uuid() {
        let bytes = identifier(Path::new("/tmp/profile/data"));
        assert_eq!(bytes[6] >> 4, 8);
        assert_eq!(bytes[8] >> 6, 0b10);
        assert_ne!(bytes, [0; 16]);
    }
}
