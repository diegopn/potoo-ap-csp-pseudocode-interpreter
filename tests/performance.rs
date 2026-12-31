use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use potoo_ap_csp_pseudocode_interpreter::{Host, Interpreter, Value, check, parse};

struct CountingAllocator;

static TRACK_ALLOCATIONS: AtomicBool = AtomicBool::new(false);
static ALLOCATED_BYTES: AtomicUsize = AtomicUsize::new(0);
static ALLOCATION_COUNT: AtomicUsize = AtomicUsize::new(0);
static TEST_LOCK: Mutex<()> = Mutex::new(());

fn serial_test() -> MutexGuard<'static, ()> {
    TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record_allocation(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record_allocation(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        record_allocation(new_size);
        unsafe { System.realloc(pointer, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn record_allocation(size: usize) {
    if TRACK_ALLOCATIONS.load(Ordering::Relaxed) {
        ALLOCATED_BYTES.fetch_add(size, Ordering::Relaxed);
        ALLOCATION_COUNT.fetch_add(1, Ordering::Relaxed);
    }
}

struct QuietHost;

impl Host for QuietHost {
    fn input(&mut self) -> Result<Value, String> {
        Ok(Value::Null)
    }

    fn display(&mut self, _value: &Value) -> Result<(), String> {
        Ok(())
    }

    fn random_integer(&mut self, lower: i64, _upper: i64) -> Result<i64, String> {
        Ok(lower)
    }

    fn observes_lines(&self) -> bool {
        false
    }

    fn on_line(
        &mut self,
        _line: usize,
        _column: usize,
        _variables: &HashMap<String, Value>,
    ) -> Result<(), String> {
        panic!("line snapshots were disabled for this host")
    }
}

#[test]
fn a_host_can_disable_unused_line_snapshots() {
    let _guard = serial_test();
    const LIST_LENGTH: usize = 10_000;
    const WRITES: usize = 500;
    let values = std::iter::repeat_n("1", LIST_LENGTH)
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!(
        "largeList ← [{values}]\nvalue ← 0\nREPEAT {WRITES} TIMES {{\n  value ← value + 1\n}}\n"
    );
    let program = check(parse(&source).expect("program should parse"))
        .expect("program should pass semantic checks");
    let mut interpreter = Interpreter::new(QuietHost);

    ALLOCATED_BYTES.store(0, Ordering::Relaxed);
    TRACK_ALLOCATIONS.store(true, Ordering::Relaxed);
    let result = interpreter.run(&program);
    TRACK_ALLOCATIONS.store(false, Ordering::Relaxed);

    let execution = result.expect("execution should not request line snapshots");
    assert_eq!(
        execution.variables.get("value"),
        Some(&Value::Number(WRITES as f64))
    );
    let allocated_bytes = ALLOCATED_BYTES.load(Ordering::Relaxed);
    assert!(
        allocated_bytes < 1_100_000,
        "skipping line snapshots for 500 statements allocated {allocated_bytes} bytes"
    );
}

#[test]
fn indexing_a_list_does_not_copy_every_element() {
    let _guard = serial_test();
    const LIST_LENGTH: usize = 10_000;
    const READS: usize = 500;
    let values = std::iter::repeat_n("1", LIST_LENGTH)
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!(
        "values ← [{values}]\ntotal ← 0\nREPEAT {READS} TIMES {{\n  total ← total + values[1]\n}}\n"
    );
    let program = check(parse(&source).expect("program should parse"))
        .expect("program should pass semantic checks");
    let mut interpreter = Interpreter::new(QuietHost);

    ALLOCATED_BYTES.store(0, Ordering::Relaxed);
    TRACK_ALLOCATIONS.store(true, Ordering::Relaxed);
    let result = interpreter.run(&program);
    TRACK_ALLOCATIONS.store(false, Ordering::Relaxed);

    let execution = result.expect("list indexing should execute");
    assert_eq!(
        execution.variables.get("total"),
        Some(&Value::Number(READS as f64))
    );
    let allocated_bytes = ALLOCATED_BYTES.load(Ordering::Relaxed);
    assert!(
        allocated_bytes < 1_100_000,
        "indexing a 10,000-element list 500 times allocated {allocated_bytes} bytes"
    );
}

#[test]
fn repeated_calls_do_not_clone_the_full_procedure_body() {
    let _guard = serial_test();
    const BODY_LENGTH: usize = 5_000;
    const CALLS: usize = 100;
    let body = "  total ← total + 1\n".repeat(BODY_LENGTH);
    let source = format!(
        "total ← 0\nPROCEDURE work() {{\n  IF (FALSE) {{\n{body}  }}\n}}\nREPEAT {CALLS} TIMES {{\n  work()\n}}\n"
    );
    let program = check(parse(&source).expect("program should parse"))
        .expect("program should pass semantic checks");
    let mut interpreter = Interpreter::new(QuietHost);

    ALLOCATION_COUNT.store(0, Ordering::Relaxed);
    TRACK_ALLOCATIONS.store(true, Ordering::Relaxed);
    let result = interpreter.run(&program);
    TRACK_ALLOCATIONS.store(false, Ordering::Relaxed);

    let execution = result.expect("procedure calls should execute");
    assert_eq!(execution.variables.get("total"), Some(&Value::Number(0.0)));
    let allocation_count = ALLOCATION_COUNT.load(Ordering::Relaxed);
    assert!(
        allocation_count < 100,
        "calling a procedure with a 5,000-statement dead branch 100 times allocated {allocation_count} times"
    );
}

#[test]
fn returning_execution_variables_does_not_duplicate_large_lists() {
    let _guard = serial_test();
    const LIST_LENGTH: usize = 10_000;
    let values = std::iter::repeat_n("1", LIST_LENGTH)
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!("largeList ← [{values}]\n");
    let program = check(parse(&source).expect("program should parse"))
        .expect("program should pass semantic checks");
    let mut interpreter = Interpreter::new(QuietHost);

    ALLOCATED_BYTES.store(0, Ordering::Relaxed);
    TRACK_ALLOCATIONS.store(true, Ordering::Relaxed);
    let result = interpreter.run(&program);
    TRACK_ALLOCATIONS.store(false, Ordering::Relaxed);

    let execution = result.expect("program should execute");
    assert!(matches!(
        execution.variables.get("largelist"),
        Some(Value::List(values)) if values.len() == LIST_LENGTH
    ));
    let allocated_bytes = ALLOCATED_BYTES.load(Ordering::Relaxed);
    assert!(
        allocated_bytes < 1_100_000,
        "returning a 10,000-element list allocated {allocated_bytes} bytes"
    );
}

#[test]
fn builtin_dispatch_does_not_allocate_a_normalized_name_each_call() {
    let _guard = serial_test();
    const CALLS: usize = 10_000;
    let source = format!("REPEAT {CALLS} TIMES {{\n  DISPLAY(1)\n}}\n");
    let program = check(parse(&source).expect("program should parse"))
        .expect("program should pass semantic checks");
    let mut interpreter = Interpreter::new(QuietHost);

    ALLOCATION_COUNT.store(0, Ordering::Relaxed);
    TRACK_ALLOCATIONS.store(true, Ordering::Relaxed);
    let result = interpreter.run(&program);
    TRACK_ALLOCATIONS.store(false, Ordering::Relaxed);

    result.expect("display calls should execute");
    let allocation_count = ALLOCATION_COUNT.load(Ordering::Relaxed);
    assert!(
        allocation_count < 100,
        "dispatching 10,000 built-in calls allocated {allocation_count} times"
    );
}

#[test]
fn repeated_variable_updates_reuse_normalized_names() {
    let _guard = serial_test();
    const WRITES: usize = 10_000;
    let source = format!("value ← 0\nREPEAT {WRITES} TIMES {{\n  value ← value + 1\n}}\n");
    let program = check(parse(&source).expect("program should parse"))
        .expect("program should pass semantic checks");
    let mut interpreter = Interpreter::new(QuietHost);

    ALLOCATION_COUNT.store(0, Ordering::Relaxed);
    TRACK_ALLOCATIONS.store(true, Ordering::Relaxed);
    let result = interpreter.run(&program);
    TRACK_ALLOCATIONS.store(false, Ordering::Relaxed);

    let execution = result.expect("variable lookup should execute");
    assert_eq!(
        execution.variables.get("value"),
        Some(&Value::Number(WRITES as f64))
    );
    let allocation_count = ALLOCATION_COUNT.load(Ordering::Relaxed);
    assert!(
        allocation_count < 100,
        "10,000 updates allocated {allocation_count} times while resolving variable names"
    );
}

#[test]
fn repeated_length_calls_do_not_copy_large_lists() {
    let _guard = serial_test();
    const LIST_LENGTH: usize = 10_000;
    const CALLS: usize = 500;
    let values = std::iter::repeat_n("1", LIST_LENGTH)
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!(
        "values ← [{values}]\ntotal ← 0\nREPEAT {CALLS} TIMES {{\n  total ← total + LENGTH(values)\n}}\n"
    );
    let program = check(parse(&source).expect("program should parse"))
        .expect("program should pass semantic checks");
    let mut interpreter = Interpreter::new(QuietHost);

    ALLOCATED_BYTES.store(0, Ordering::Relaxed);
    TRACK_ALLOCATIONS.store(true, Ordering::Relaxed);
    let result = interpreter.run(&program);
    TRACK_ALLOCATIONS.store(false, Ordering::Relaxed);

    let execution = result.expect("list length calls should execute");
    assert_eq!(
        execution.variables.get("total"),
        Some(&Value::Number((LIST_LENGTH * CALLS) as f64))
    );
    let allocated_bytes = ALLOCATED_BYTES.load(Ordering::Relaxed);
    assert!(
        allocated_bytes < 1_100_000,
        "500 LENGTH calls on a 10,000-element list allocated {allocated_bytes} bytes"
    );
}

#[test]
fn list_mutations_reuse_the_owned_list_storage() {
    let _guard = serial_test();
    const LIST_LENGTH: usize = 10_000;
    const MUTATIONS: usize = 500;
    let values = std::iter::repeat_n("1", LIST_LENGTH)
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!(
        "values ← [{values}]\nREPEAT {MUTATIONS} TIMES {{\n  INSERT(values, 1, 2)\n  REMOVE(values, 1)\n}}\nREPEAT {MUTATIONS} TIMES {{\n  APPEND(values, 2)\n}}\n"
    );
    let program = check(parse(&source).expect("program should parse"))
        .expect("program should pass semantic checks");
    let mut interpreter = Interpreter::new(QuietHost);

    ALLOCATED_BYTES.store(0, Ordering::Relaxed);
    TRACK_ALLOCATIONS.store(true, Ordering::Relaxed);
    let result = interpreter.run(&program);
    TRACK_ALLOCATIONS.store(false, Ordering::Relaxed);

    let execution = result.expect("list mutations should execute");
    assert!(matches!(
        execution.variables.get("values"),
        Some(Value::List(values)) if values.len() == LIST_LENGTH + MUTATIONS
    ));
    let allocated_bytes = ALLOCATED_BYTES.load(Ordering::Relaxed);
    assert!(
        allocated_bytes < 1_100_000,
        "1,500 mutations of a 10,000-element list allocated {allocated_bytes} bytes"
    );
}

#[test]
fn indexed_assignments_mutate_large_lists_in_place() {
    let _guard = serial_test();
    const LIST_LENGTH: usize = 10_000;
    const WRITES: usize = 500;
    let values = std::iter::repeat_n("1", LIST_LENGTH)
        .collect::<Vec<_>>()
        .join(", ");
    let source =
        format!("values ← [{values}]\nREPEAT {WRITES} TIMES {{\n  values[1] ← values[1] + 1\n}}\n");
    let program = check(parse(&source).expect("program should parse"))
        .expect("program should pass semantic checks");
    let mut interpreter = Interpreter::new(QuietHost);

    ALLOCATED_BYTES.store(0, Ordering::Relaxed);
    TRACK_ALLOCATIONS.store(true, Ordering::Relaxed);
    let result = interpreter.run(&program);
    TRACK_ALLOCATIONS.store(false, Ordering::Relaxed);

    let execution = result.expect("indexed assignments should execute");
    assert!(matches!(
        execution.variables.get("values"),
        Some(Value::List(values)) if values.len() == LIST_LENGTH && values.first() == Some(&Value::Number((WRITES + 1) as f64))
    ));
    let allocated_bytes = ALLOCATED_BYTES.load(Ordering::Relaxed);
    assert!(
        allocated_bytes < 1_100_000,
        "500 indexed assignments in a 10,000-element list allocated {allocated_bytes} bytes"
    );
}

#[test]
fn editor_tokens_do_not_allocate_an_offset_for_every_character() {
    let _guard = serial_test();
    let source = format!("{}IF TRUE", " ".repeat(2 * 1024 * 1024));
    ALLOCATED_BYTES.store(0, Ordering::Relaxed);
    TRACK_ALLOCATIONS.store(true, Ordering::Relaxed);
    let tokens = potoo_ap_csp_pseudocode_interpreter::editor_tokens(&source, &|| false);
    TRACK_ALLOCATIONS.store(false, Ordering::Relaxed);

    let tokens = tokens.expect("tokenization should complete");
    assert_eq!(tokens.len(), 2);
    assert_eq!(tokens[0].range.start, 2 * 1024 * 1024);
    let allocated = ALLOCATED_BYTES.load(Ordering::Relaxed);
    assert!(
        allocated < 1024 * 1024,
        "editor tokenization allocated {allocated} bytes"
    );
}

#[test]
fn repeated_targets_do_not_allocate_a_name_per_statement() {
    let _guard = serial_test();
    let source = "counter ← counter + 1\n".repeat(20_000);
    let program = parse(&source).unwrap();
    ALLOCATION_COUNT.store(0, Ordering::Relaxed);
    TRACK_ALLOCATIONS.store(true, Ordering::Relaxed);
    let names = program.declared_identifiers();
    TRACK_ALLOCATIONS.store(false, Ordering::Relaxed);
    assert_eq!(names, ["counter"]);
    assert!(ALLOCATION_COUNT.load(Ordering::Relaxed) < 100);
}

#[test]
fn invalid_boolean_does_not_copy_a_large_list() {
    let _guard = serial_test();
    let values = std::iter::repeat_n("1", 10_000)
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!("flag ← [{values}] AND TRUE");
    let program = check(parse(&source).unwrap()).unwrap();
    let mut interpreter = Interpreter::new(QuietHost);

    ALLOCATED_BYTES.store(0, Ordering::Relaxed);
    TRACK_ALLOCATIONS.store(true, Ordering::Relaxed);
    let result = interpreter.run(&program);
    TRACK_ALLOCATIONS.store(false, Ordering::Relaxed);
    let allocated = ALLOCATED_BYTES.load(Ordering::Relaxed);
    assert_eq!(result.err().unwrap().message, "expected a Boolean");
    eprintln!("invalid boolean allocations: {allocated} bytes");
    assert!(
        allocated < 1_200_000,
        "invalid boolean allocated {allocated} bytes"
    );
}
