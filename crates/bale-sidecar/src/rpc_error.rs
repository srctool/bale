// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

use bale_core::Error;
use bale_core::safety::Refusal;
use srctool_sprout::{ErrorCode, RpcError};

/// The numbers of Bale's Protocol note; `data.code` carries the name.
pub fn rpc_error(error: &Error) -> RpcError {
    let code = match error {
        Error::PasswordWrong | Error::PasswordWrongFor(_) => ErrorCode::Sprout(-32012),
        Error::Unsupported(_) | Error::Damaged(_) => ErrorCode::Sprout(-32015),
        Error::Refused(Refusal::Ratio) => ErrorCode::Sprout(-32011),
        Error::Refused(_) => ErrorCode::Sprout(-32010),
        Error::VolumeMissing(_) => ErrorCode::Sprout(-32013),
        Error::Cancelled => ErrorCode::Cancelled,
        Error::Exists(_) => ErrorCode::Conflict,
        Error::Io(e) if e.kind() == std::io::ErrorKind::NotFound => ErrorCode::NotFound,
        Error::Io(_) => ErrorCode::InternalError,
    };
    RpcError::with_message(code, error.to_string()).with_data_code(error.code(), None)
}
