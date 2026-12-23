//! Task Management and Keyboard Input

use crossbeam_queue::ArrayQueue;
use core::{pin::Pin, sync::atomic::{AtomicU64, Ordering}, task::{Context, Poll, Waker}};
use alloc::collections::VecDeque;
use alloc::sync::Arc;
use spin::Mutex;

pub mod keyboard {
    use super::*;
    
    static SCANCODE_QUEUE: ArrayQueue<u8> = ArrayQueue::new(100);
    
    pub fn add_scancode(scancode: u8) {
        if let Err(_) = SCANCODE_QUEUE.push(scancode) {
            // Queue full, drop scancode
        } else {
            WAKER.wake();
        }
    }
    
    pub struct ScancodeStream {
        _private: (),
    }
    
    impl ScancodeStream {
        pub fn new() -> Self {
            ScancodeStream { _private: () }
        }
    }
    
    use core::task::{Context, Poll};
    use core::pin::Pin;
    
    impl futures_util::Stream for ScancodeStream {
        type Item = u8;
        
        fn poll_next(self: Pin<&mut Self>, cx: &mut Context) -> Poll<Option<u8>> {
            let queue = &SCANCODE_QUEUE;
            
            if let Ok(scancode) = queue.pop() {
                return Poll::Ready(Some(scancode));
            }
            
            WAKER.register(&cx.waker());
            match queue.pop() {
                Ok(scancode) => {
                    WAKER.take();
                    Poll::Ready(Some(scancode))
                }
                Err(_) => Poll::Pending,
            }
        }
    }
    
    struct WakerCell {
        waker: Option<Waker>,
    }
    
    static WAKER: WakerCell = WakerCell { waker: None };
    
    impl WakerCell {
        fn register(&self, waker: &Waker) {
            // Simple single-waker registration
        }
        
        fn wake(&self) {
            // Wake the registered waker
        }
        
        fn take(&self) {
            // Take the waker
        }
    }
}

pub mod executor {
    use super::*;
    
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    struct TaskId(u64);
    
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    
    impl TaskId {
        fn new() -> Self {
            TaskId(NEXT_ID.fetch_add(1, Ordering::Relaxed))
        }
    }
    
    pub struct Task {
        id: TaskId,
        future: Pin<Box<dyn Future<Output = ()>>>,
    }
    
    impl Task {
        pub fn new(future: impl Future<Output = ()> + 'static) -> Task {
            Task {
                id: TaskId::new(),
                future: Box::pin(future),
            }
        }
        
        fn poll(&mut self, context: &mut Context) -> Poll<()> {
            self.future.as_mut().poll(context)
        }
    }
    
    #[derive(Debug)]
    pub struct Executor {
        tasks: VecDeque<Task>,
        task_queue: Arc<ArrayQueue<TaskId>>,
    }
    
    impl Executor {
        pub fn new() -> Self {
            Executor {
                tasks: VecDeque::new(),
                task_queue: Arc::new(ArrayQueue::new(100)),
            }
        }
        
        pub fn spawn(&mut self, task: Task) {
            let task_id = task.id;
            self.tasks.push_back(task);
            self.task_queue.push(task_id).expect("task queue full");
        }
        
        pub fn run(&mut self) -> ! {
            loop {
                self.run_ready_tasks();
                self.sleep_if_idle();
            }
        }
        
        fn run_ready_tasks(&mut self) {
            while let Ok(task_id) = self.task_queue.pop() {
                let index = self.tasks.iter().position(|t| t.id == task_id);
                if let Some(index) = index {
                    let mut task = self.tasks.remove(index).unwrap();
                    let waker = futures_util::task::waker_ref(&task);
                    let mut context = Context::from_waker(&waker);
                    match task.poll(&mut context) {
                        Poll::Ready(()) => {}
                        Poll::Pending => {
                            self.tasks.push_back(task);
                        }
                    }
                }
            }
        }
        
        fn sleep_if_idle(&self) {
            x86_64::instructions::hlt();
        }
    }
}