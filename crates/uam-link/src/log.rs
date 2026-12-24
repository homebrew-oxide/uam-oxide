// SPDX-License-Identifier: MIT
// Copyright (C) 2010 Intel Corporation

/// The messages of the linker. Some steps go on behind an error, so there can be several.
#[doc(alias = "InfoLog")]
#[derive(Clone, Debug, Default)]
pub struct Log {
    pub text: String,
    pub failed: bool,
}

impl Log {
    /// Adds a message as it is. Not every message ends with a line break.
    #[doc(alias = "linker_error")]
    pub fn error(&mut self, message: &str) {
        self.text.push_str("error: ");
        self.text.push_str(message);
        self.failed = true;
    }

    #[doc(alias = "linker_warning")]
    pub fn warning(&mut self, message: &str) {
        self.text.push_str("warning: ");
        self.text.push_str(message);
    }

    /// `None` if there was an error, so that `?` leaves the step.
    pub fn check(&self) -> Option<()> {
        (!self.failed).then_some(())
    }
}
