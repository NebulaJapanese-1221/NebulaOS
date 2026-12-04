pub mod keyboard;
pub mod mouse;
mod ps2;

pub fn enable_interrupts(mouse_present: bool) -> Result<(), ps2::Error> {
	ps2::enable_controller_irqs(mouse_present)?;
	unsafe { crate::kernel::interrupts::enable_ps2_irqs(mouse_present); }
	Ok(())
}
