//! Charsets that use more than one byte for some characters: Big5, GBK, GB18030, EUC-KR, `Shift_JIS`, EUC-JP
//! and Java's modified UTF-8.

#[cfg(any(
    feature = "gb18030",
    feature = "big5",
    feature = "euc-kr",
    feature = "shift_jis",
    feature = "euc-jp"
))]
mod bulk;

#[cfg(any(feature = "euc-kr", feature = "shift_jis", feature = "euc-jp"))]
mod table;

#[cfg(feature = "gb18030")]
mod gb18030;
#[cfg(feature = "gb18030")]
pub use gb18030::*;

#[cfg(feature = "gbk")]
mod gbk;
#[cfg(feature = "gbk")]
pub use gbk::*;

#[cfg(feature = "big5")]
mod big5;
#[cfg(feature = "big5")]
pub use big5::*;

#[cfg(feature = "euc-kr")]
mod euc_kr;
#[cfg(feature = "euc-kr")]
pub use euc_kr::*;

#[cfg(any(feature = "shift_jis", feature = "euc-jp"))]
mod jis;

#[cfg(feature = "shift_jis")]
mod shift_jis;
#[cfg(feature = "shift_jis")]
pub use shift_jis::*;

#[cfg(feature = "euc-jp")]
mod euc_jp;
#[cfg(feature = "euc-jp")]
pub use euc_jp::*;

#[cfg(feature = "java")]
mod java_utf;
#[cfg(feature = "java")]
pub use java_utf::*;
