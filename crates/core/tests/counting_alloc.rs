//! The counting allocator, installed for real (D-059). Each test uses its own
//! category, because tests run in parallel and the counters are global.

use engine_core::memory::{self, Category, CountingAllocator};

#[global_allocator]
static ALLOC: CountingAllocator = CountingAllocator;

fn current(category: Category) -> u64 {
    memory::snapshot()
        .expect("allocator installed")
        .get(category)
        .current
}

#[test]
fn scoped_allocations_are_counted_and_freed_back() {
    let before = current(Category::Meshes);
    let block = {
        let _m = memory::scope(Category::Meshes);
        vec![7u8; 10_000]
    };
    assert_eq!(current(Category::Meshes), before + 10_000);
    // Freed outside the scope: still credited back to Meshes.
    drop(block);
    assert_eq!(current(Category::Meshes), before);
    let stats = memory::snapshot().unwrap().get(Category::Meshes);
    assert!(stats.peak >= 10_000 && stats.allocations >= 1);
}

#[test]
fn growth_and_shrinking_follow_the_original_category() {
    let before = current(Category::Textures);
    let mut v: Vec<u8> = {
        let _t = memory::scope(Category::Textures);
        Vec::with_capacity(100)
    };
    // Grows outside the scope, but stays a Textures block.
    v.reserve_exact(5_000);
    assert_eq!(current(Category::Textures), before + v.capacity() as u64);
    v.shrink_to(10);
    assert_eq!(current(Category::Textures), before + v.capacity() as u64);
    drop(v);
    assert_eq!(current(Category::Textures), before);
}

#[test]
fn blocks_freed_on_another_thread_are_credited_back() {
    let before = current(Category::Audio);
    let block = {
        let _a = memory::scope(Category::Audio);
        vec![0u32; 1_000]
    };
    assert_eq!(current(Category::Audio), before + 4_000);
    std::thread::spawn(move || drop(block)).join().unwrap();
    assert_eq!(current(Category::Audio), before);
}

#[test]
fn over_aligned_blocks_keep_their_alignment_and_scopes_nest() {
    #[repr(align(64))]
    struct Wide([u8; 64]);

    let before = current(Category::Render);
    let _r = memory::scope(Category::Render);
    let wide = Box::new(Wide([1; 64]));
    assert_eq!(&*wide as *const Wide as usize % 64, 0);
    assert_eq!(wide.0[63], 1);
    {
        let _s = memory::scope(Category::Sim);
        let _inner = Box::new(1u64);
    }
    // Back in Render after the inner scope.
    let more = Box::new([0u8; 36]);
    assert_eq!(current(Category::Render), before + 64 + 36);
    drop((wide, more));
    assert_eq!(current(Category::Render), before);
}
