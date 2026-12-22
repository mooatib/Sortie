pub struct JobCounter {
    running: usize,
    limit: usize,
}

impl JobCounter {
    pub fn new(limit: usize) -> Self {
        Self { running: 0, limit }
    }

    pub fn has_capacity(&self) -> bool {
        self.running < self.limit
    }

    pub fn start(&mut self) {
        self.running += 1;
    }

    pub fn finish(&mut self) {
        self.running = self.running.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_new_jobs_at_the_limit() {
        let mut jobs = JobCounter::new(2);
        jobs.start();
        assert!(jobs.has_capacity());
        jobs.start();
        assert!(!jobs.has_capacity());
    }

    #[test]
    fn finishing_a_job_frees_a_slot() {
        let mut jobs = JobCounter::new(1);
        jobs.start();
        jobs.finish();
        assert!(jobs.has_capacity());
    }

    #[test]
    fn finish_without_start_does_not_underflow() {
        let mut jobs = JobCounter::new(1);
        jobs.finish();
        jobs.start();
        assert!(!jobs.has_capacity());
    }
}
