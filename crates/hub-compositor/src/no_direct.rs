//! The screen itself, in a build for desktops alone (ADR-0092): there is none.

use std::time::Duration;

use anyhow::{Result, bail};
use calloop::LoopHandle;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::RenderElement;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::utils::{Physical, Size};

use crate::backend::{MouseStyle, Shown};
use crate::displays::{Looked, There, Wanted};
use crate::hdr::Brightness;
use crate::screen::Screen;

/// Which there cannot be.
pub enum Direct {}

impl Direct {
    pub fn open(_: &LoopHandle<'static, Screen>, _: Option<&str>) -> Result<Self> {
        bail!("this build of Credenza needs a desktop");
    }

    pub fn set_mouse(&mut self, _: MouseStyle) {
        match *self {}
    }

    pub fn look(&mut self, wanted: &Wanted) -> Looked {
        // As with frames: nothing else would ask.
        let _ = wanted.attempts(&[]);
        match *self {}
    }

    pub fn displays(&self) -> There {
        match *self {}
    }

    pub fn vary(&mut self, _: bool) {
        match *self {}
    }

    pub fn varies(&self) -> bool {
        match *self {}
    }

    pub fn brightness(&self) -> Option<Brightness> {
        match *self {}
    }

    pub fn has_hdr(&self) -> bool {
        match *self {}
    }

    pub fn set_hdr(&mut self, _: bool) -> bool {
        match *self {}
    }

    pub fn renderer(&mut self) -> &mut GlesRenderer {
        match *self {}
    }

    pub fn size(&self) -> Size<i32, Physical> {
        match *self {}
    }

    pub fn refresh(&self) -> Option<i32> {
        match *self {}
    }

    pub fn show<E: RenderElement<GlesRenderer>>(
        &mut self,
        _: &mut OutputDamageTracker,
        _: &[E],
    ) -> Shown {
        // Said here too, as nothing else would make one.
        let _ = Shown::Nowhere(Duration::ZERO);
        match *self {}
    }
}

impl Screen {
    pub(crate) fn go_to_console(&mut self, _: i32) {}
}
