#pragma once

// The converter's one way of spreading work over cores.

#include <algorithm>
#include <atomic>
#include <cstddef>
#include <exception>
#include <mutex>
#include <thread>
#include <vector>

namespace noolith
{
// Threads to use for `requested` (0 = one per core), never fewer than 1.
inline unsigned ThreadCount(unsigned requested)
{
    return std::max(1u, requested ? requested : std::thread::hardware_concurrency());
}

// Runs fn(i) for i in [0, count) on up to `threads` threads (0 = one per core), the calling thread
// among them. The first exception fn throws stops the remaining work and is rethrown here once every
// thread has finished, so an exception never escapes a worker thread (which would end the process).
template <typename Fn>
void ParallelFor(std::size_t count, unsigned threads, Fn&& fn)
{
    if (count == 0)
        return;
    const unsigned n = static_cast<unsigned>(std::min<std::size_t>(ThreadCount(threads), count));

    std::atomic<std::size_t> next{0};
    std::exception_ptr error;
    std::mutex errorMutex;
    auto worker = [&]() noexcept {
        try
        {
            for (std::size_t i = next++; i < count; i = next++)
                fn(i);
        }
        catch (...)
        {
            {
                std::lock_guard<std::mutex> lock(errorMutex);
                if (!error)
                    error = std::current_exception();
            }
            next = count; // hand out no more work
        }
    };

    std::vector<std::thread> pool;
    try
    {
        pool.reserve(n - 1);
        for (unsigned t = 1; t < n; ++t)
            pool.emplace_back(worker);
    }
    catch (...)
    {
        // Out of threads: the ones started and this one share the work.
    }
    worker();
    for (std::thread& t : pool)
        t.join();
    if (error)
        std::rethrow_exception(error);
}
} // namespace noolith
