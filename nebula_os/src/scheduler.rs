use alloc::vec;
use alloc::vec::Vec;
use core::arch::{asm, global_asm};
use spin::Mutex;
use x86_64::instructions::port::Port;
use x86_64::structures::paging::{PhysFrame, Size4KiB};
use x86_64::VirtAddr;

use crate::memory::UserAddressSpace;

const KERNEL_STACK_SIZE: usize = 32 * 1024;
const PIT_FREQUENCY: u32 = 100;
const PIT_INPUT_FREQUENCY: u32 = 1_193_182;
pub const SYS_YIELD: u64 = 1;
pub const SYS_EXIT: u64 = 2;

global_asm!(
    ".global nebula_context_switch",
    "nebula_context_switch:",
    "push rbx",
    "push rbp",
    "push r12",
    "push r13",
    "push r14",
    "push r15",
    "mov [rdi], rsp",
    "mov rsp, [rsi]",
    "pop r15",
    "pop r14",
    "pop r13",
    "pop r12",
    "pop rbp",
    "pop rbx",
    "ret",
    ".global nebula_syscall_entry",
    "nebula_syscall_entry:",
    "cld",
    "push rax",
    "push rbx",
    "push rcx",
    "push rdx",
    "push rbp",
    "push rsi",
    "push rdi",
    "push r8",
    "push r9",
    "push r10",
    "push r11",
    "push r12",
    "push r13",
    "push r14",
    "push r15",
    "mov rdi, [rsp + 112]",
    "mov rsi, [rsp + 64]",
    "mov rdx, [rsp + 72]",
    "mov rcx, [rsp + 88]",
    "call nebula_syscall_dispatch",
    "mov [rsp + 112], rax",
    "pop r15",
    "pop r14",
    "pop r13",
    "pop r12",
    "pop r11",
    "pop r10",
    "pop r9",
    "pop r8",
    "pop rdi",
    "pop rsi",
    "pop rbp",
    "pop rdx",
    "pop rcx",
    "pop rbx",
    "pop rax",
    "iretq",
);

extern "C" {
    fn nebula_context_switch(old_stack: *mut usize, new_stack: usize);
    fn nebula_syscall_entry();
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TaskState {
    Runnable,
    Terminated,
    Reaped,
}

enum TaskKind {
    Kernel(fn() -> !),
    User { entry: VirtAddr, stack: VirtAddr },
}

struct Task {
    stack: Vec<u8>,
    stack_pointer: usize,
    root_frame: PhysFrame<Size4KiB>,
    user_address_space: Option<UserAddressSpace>,
    kind: TaskKind,
    state: TaskState,
}

struct Scheduler {
    tasks: Vec<Task>,
    current: Option<usize>,
    bootstrap_stack: usize,
    kernel_root: Option<PhysFrame<Size4KiB>>,
    initialized: bool,
}

impl Scheduler {
    const fn new() -> Self {
        Self {
            tasks: Vec::new(),
            current: None,
            bootstrap_stack: 0,
            kernel_root: None,
            initialized: false,
        }
    }

    fn next_task(&self) -> Option<usize> {
        if self.tasks.is_empty() {
            return None;
        }

        let start = self.current.unwrap_or(self.tasks.len() - 1);
        (1..=self.tasks.len()).find_map(|offset| {
            let index = (start + offset) % self.tasks.len();
            (self.tasks[index].state == TaskState::Runnable).then_some(index)
        })
    }
}

static SCHEDULER: Mutex<Scheduler> = Mutex::new(Scheduler::new());

pub fn init() -> Result<(), &'static str> {
    let (kernel_root, _) = x86_64::registers::control::Cr3::read();
    x86_64::instructions::interrupts::without_interrupts(|| {
        let mut scheduler = SCHEDULER.lock();
        if scheduler.initialized {
            return Err("scheduler was already initialized");
        }
        scheduler.kernel_root = Some(kernel_root);
        scheduler.initialized = true;
        Ok(())
    })?;

    configure_pit();
    crate::interrupts::set_irq_handler(0, timer_tick);
    Ok(())
}

pub fn syscall_entry_address() -> VirtAddr {
    VirtAddr::new(nebula_syscall_entry as *const () as usize as u64)
}

pub fn spawn_kernel_task(entry: fn() -> !) -> Result<usize, &'static str> {
    let root_frame = x86_64::instructions::interrupts::without_interrupts(|| {
        SCHEDULER
            .lock()
            .kernel_root
            .ok_or("scheduler is not initialized")
    })?;
    add_task(TaskKind::Kernel(entry), root_frame, None)
}

pub fn spawn_user_program(elf_image: &[u8]) -> Result<usize, &'static str> {
    let address_space = crate::memory::create_user_address_space(elf_image)?;
    let root_frame = address_space.root_frame;
    add_task(
        TaskKind::User {
            entry: address_space.entry_point,
            stack: address_space.stack_pointer,
        },
        root_frame,
        Some(address_space),
    )
}

fn add_task(
    kind: TaskKind,
    root_frame: PhysFrame<Size4KiB>,
    mut user_address_space: Option<UserAddressSpace>,
) -> Result<usize, &'static str> {
    let mut stack = vec![0; KERNEL_STACK_SIZE];
    let stack_top = (stack.as_mut_ptr() as usize + stack.len()) & !0xF;
    let initial_stack = stack_top
        .checked_sub(8 * core::mem::size_of::<usize>())
        .ok_or("kernel task stack is too small")?;

    unsafe {
        let words = initial_stack as *mut usize;
        core::ptr::write_bytes(words, 0, 8);
        words.add(6).write(task_bootstrap as *const () as usize);
    }

    let result = x86_64::instructions::interrupts::without_interrupts(|| {
        let mut scheduler = SCHEDULER.lock();
        if !scheduler.initialized {
            return Err("scheduler is not initialized");
        }
        let id = scheduler.tasks.len();
        scheduler.tasks.push(Task {
            stack,
            stack_pointer: initial_stack,
            root_frame,
            user_address_space: user_address_space.take(),
            kind,
            state: TaskState::Runnable,
        });
        Ok(id)
    });
    if result.is_err() {
        if let Some(address_space) = user_address_space {
            if let Err(error) = crate::memory::destroy_user_address_space(address_space) {
                crate::serial_println!("failed to reclaim rejected user address space: {}", error);
            }
        }
    }
    result
}

fn timer_tick() {
    schedule();
}

pub fn yield_now() {
    schedule();
}

fn schedule() {
    let interrupts_were_enabled = x86_64::registers::rflags::read()
        .contains(x86_64::registers::rflags::RFlags::INTERRUPT_FLAG);
    x86_64::instructions::interrupts::disable();
    let transition = {
        let mut scheduler = SCHEDULER.lock();
        if !scheduler.initialized {
            None
        } else {
            let next = scheduler.next_task();
            if scheduler.current == next {
                None
            } else if let Some(kernel_root) = scheduler.kernel_root {
                let old_stack = match scheduler.current {
                    Some(index) => &mut scheduler.tasks[index].stack_pointer as *mut usize,
                    None => &mut scheduler.bootstrap_stack as *mut usize,
                };
                let next_stack = match next {
                    Some(index) => scheduler.tasks[index].stack_pointer,
                    None => scheduler.bootstrap_stack,
                };
                let next_kernel_stack = next.map(|index| {
                    let stack = &scheduler.tasks[index].stack;
                    VirtAddr::new(((stack.as_ptr() as usize + stack.len()) & !0xF) as u64)
                });
                let next_root = next
                    .map(|index| scheduler.tasks[index].root_frame)
                    .unwrap_or(kernel_root);
                scheduler.current = next;
                Some((old_stack, next_stack, next_root, next_kernel_stack))
            } else {
                None
            }
        }
    };

    if let Some((old_stack, next_stack, next_root, next_kernel_stack)) = transition {
        unsafe {
            if let Some(kernel_stack) = next_kernel_stack {
                crate::gdt::set_kernel_stack(kernel_stack);
            }
            x86_64::registers::control::Cr3::write(
                next_root,
                x86_64::registers::control::Cr3Flags::empty(),
            );
            nebula_context_switch(old_stack, next_stack);
        }
        reap_terminated_tasks();
    }
    if interrupts_were_enabled {
        x86_64::instructions::interrupts::enable();
    }
}

fn task_bootstrap() -> ! {
    let (kind, root_frame, kernel_stack_top) = {
        let scheduler = SCHEDULER.lock();
        let index = scheduler
            .current
            .expect("task bootstrap without a current task");
        let task = &scheduler.tasks[index];
        let stack_top = (task.stack.as_ptr() as usize + task.stack.len()) & !0xF;
        let kind = match &task.kind {
            TaskKind::Kernel(entry) => TaskKind::Kernel(*entry),
            TaskKind::User { entry, stack } => TaskKind::User {
                entry: *entry,
                stack: *stack,
            },
        };
        (kind, task.root_frame, VirtAddr::new(stack_top as u64))
    };

    crate::gdt::set_kernel_stack(kernel_stack_top);
    match kind {
        TaskKind::Kernel(entry) => {
            x86_64::instructions::interrupts::enable();
            entry()
        }
        TaskKind::User { entry, stack } => unsafe {
            crate::memory::activate_address_space(root_frame);
            enter_user_mode(entry, stack);
        },
    }
}

unsafe fn enter_user_mode(entry: VirtAddr, stack: VirtAddr) -> ! {
    let user_code = u64::from(crate::gdt::user_code_selector());
    let user_data = u64::from(crate::gdt::user_data_selector());
    unsafe {
        asm!(
            "push {user_data}",
            "push {user_stack}",
            "pushfq",
            "or qword ptr [rsp], 0x200",
            "push {user_code}",
            "push {user_entry}",
            "iretq",
            user_data = in(reg) user_data,
            user_stack = in(reg) stack.as_u64(),
            user_code = in(reg) user_code,
            user_entry = in(reg) entry.as_u64(),
            options(noreturn),
        );
    }
}

pub extern "C" fn syscall_dispatch(
    number: u64,
    _argument0: u64,
    _argument1: u64,
    _argument2: u64,
) -> u64 {
    match number {
        SYS_YIELD => {
            schedule();
            0
        }
        SYS_EXIT => {
            terminate_current_task();
            schedule();
            0
        }
        _ => u64::MAX,
    }
}

fn terminate_current_task() {
    x86_64::instructions::interrupts::without_interrupts(|| {
        let mut scheduler = SCHEDULER.lock();
        if let Some(index) = scheduler.current {
            scheduler.tasks[index].state = TaskState::Terminated;
        }
    });
}

fn reap_terminated_tasks() {
    x86_64::instructions::interrupts::without_interrupts(|| {
        let mut scheduler = SCHEDULER.lock();
        let current = scheduler.current;
        let kernel_root = scheduler.kernel_root;
        for (index, task) in scheduler.tasks.iter_mut().enumerate() {
            if task.state != TaskState::Terminated || current == Some(index) {
                continue;
            }
            if let Some(address_space) = task.user_address_space.take() {
                if let Err(error) = crate::memory::destroy_user_address_space(address_space) {
                    crate::serial_println!("failed to reclaim user address space: {}", error);
                }
            }
            task.stack.clear();
            if let Some(kernel_root) = kernel_root {
                task.root_frame = kernel_root;
            }
            task.state = TaskState::Reaped;
        }
    });
}

fn configure_pit() {
    let divisor = (PIT_INPUT_FREQUENCY / PIT_FREQUENCY) as u16;
    let mut command: Port<u8> = Port::new(0x43);
    let mut channel0: Port<u8> = Port::new(0x40);
    unsafe {
        command.write(0x36);
        channel0.write(divisor as u8);
        channel0.write((divisor >> 8) as u8);
    }
}

#[no_mangle]
pub extern "C" fn nebula_syscall_dispatch(
    number: u64,
    argument0: u64,
    argument1: u64,
    argument2: u64,
) -> u64 {
    syscall_dispatch(number, argument0, argument1, argument2)
}
