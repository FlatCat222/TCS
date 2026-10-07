//! A thin job interface for data-parallel work (handoff section 3: rayon,
//! wrapped so it can be replaced).
//!
//! With the `jobs` feature the work is spread over rayon's global thread
//! pool (its size follows the `RAYON_NUM_THREADS` environment variable, or
//! the number of cores). Without it everything runs in order on the calling
//! thread, so crates that only need the interface (and targets such as the
//! single-core Raspberry Pi Zero) carry no threading dependency.
//!
//! Every function gives the same result either way: jobs only ever touch
//! their own item or chunk.

/// How many threads jobs are spread over (1 without the `jobs` feature).
pub fn thread_count() -> usize {
    #[cfg(feature = "jobs")]
    {
        rayon::current_num_threads()
    }
    #[cfg(not(feature = "jobs"))]
    {
        1
    }
}

/// Calls `f(index, item)` for every item, possibly in parallel.
pub fn for_each_mut<T, F>(items: &mut [T], f: F)
where
    T: Send,
    F: Fn(usize, &mut T) + Sync + Send,
{
    #[cfg(feature = "jobs")]
    {
        use rayon::prelude::*;
        items
            .par_iter_mut()
            .enumerate()
            .for_each(|(i, item)| f(i, item));
    }
    #[cfg(not(feature = "jobs"))]
    {
        for (i, item) in items.iter_mut().enumerate() {
            f(i, item);
        }
    }
}

/// Splits `items` into chunks of `chunk_len` (the last may be shorter) and
/// calls `f(chunk_index, chunk)` for each, possibly in parallel.
pub fn for_each_chunk_mut<T, F>(items: &mut [T], chunk_len: usize, f: F)
where
    T: Send,
    F: Fn(usize, &mut [T]) + Sync + Send,
{
    let chunk_len = chunk_len.max(1);
    #[cfg(feature = "jobs")]
    {
        use rayon::prelude::*;
        items
            .par_chunks_mut(chunk_len)
            .enumerate()
            .for_each(|(i, chunk)| f(i, chunk));
    }
    #[cfg(not(feature = "jobs"))]
    {
        for (i, chunk) in items.chunks_mut(chunk_len).enumerate() {
            f(i, chunk);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_is_visited_once_with_its_index() {
        let mut items = vec![0usize; 1000];
        for_each_mut(&mut items, |i, item| *item += i + 1);
        assert!(items.iter().enumerate().all(|(i, v)| *v == i + 1));
    }

    #[test]
    fn chunks_cover_everything_including_a_short_last_chunk() {
        let mut items = vec![0usize; 103];
        for_each_chunk_mut(&mut items, 10, |c, chunk| {
            for v in chunk {
                *v = c;
            }
        });
        assert!(items.iter().enumerate().all(|(i, v)| *v == i / 10));
        assert!(thread_count() >= 1);
    }
}
