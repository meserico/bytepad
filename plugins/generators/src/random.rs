use bytepad_plugin::Error;

const BLOCK: usize = 4096;

pub struct Random<F> {
    source: F,
    bytes: Vec<u8>,
}

impl<F: FnMut(usize) -> Result<Vec<u8>, Error>> Random<F> {
    pub fn new(source: F) -> Self {
        Self {
            source,
            bytes: Vec::new(),
        }
    }

    pub fn bytes(&mut self, count: usize) -> Result<Vec<u8>, Error> {
        while self.bytes.len() < count {
            let more = (self.source)(BLOCK)?;
            if more.is_empty() {
                return Err("no random data".into());
            }
            self.bytes.extend(more);
        }
        Ok(self.bytes.split_off(self.bytes.len() - count))
    }

    pub fn below(&mut self, limit: u128) -> Result<u128, Error> {
        if limit <= 1 {
            return Ok(0);
        }
        let bits = 128 - (limit - 1).leading_zeros();
        let count = bits.div_ceil(8) as usize;
        loop {
            let value = self
                .bytes(count)?
                .into_iter()
                .fold(0, |value, byte| value << 8 | u128::from(byte));
            let value = value & (u128::MAX >> (128 - bits));
            if value < limit {
                return Ok(value);
            }
        }
    }

    pub fn index(&mut self, count: usize) -> Result<usize, Error> {
        Ok(self.below(count as u128)? as usize)
    }

    pub fn between(&mut self, low: usize, high: usize) -> Result<usize, Error> {
        Ok(low + self.index(high - low + 1)?)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn fake() -> Random<impl FnMut(usize) -> Result<Vec<u8>, Error>> {
        let mut state = 1u64;
        Random::new(move |count| {
            let next = |_| {
                state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                (state >> 56) as u8
            };
            Ok((0..count).map(next).collect())
        })
    }

    #[test]
    fn values_cover_the_range_evenly() {
        let mut random = fake();
        let mut seen = [0; 5];
        for _ in 0..5000 {
            seen[random.index(5).unwrap()] += 1;
        }
        assert!(seen.iter().all(|count| (850..1150).contains(count)), "{seen:?}");
        assert_eq!(random.below(0).unwrap(), 0);
        random.below(u128::MAX).unwrap();
        assert!(Random::new(|_| Ok(Vec::new())).below(9).is_err());
    }
}
