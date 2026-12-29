const WORDS: &str = "lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt ut labore et dolore magna aliqua enim ad minim veniam quis nostrud exercitation ullamco laboris nisi aliquip ex ea commodo consequat duis aute irure in reprehenderit voluptate velit esse cillum fugiat nulla pariatur excepteur sint occaecat cupidatat non proident sunt culpa qui officia deserunt mollit anim id est laborum";

pub fn text(count: usize, seed: usize) -> String {
    let words: Vec<&str> = WORDS.split(' ').collect();
    let mut state = seed as u64 * 0x9E37_79B9 + 7;
    let mut next = |below: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % below
    };
    let mut text = String::new();
    let mut left = 0;
    for index in 0..count {
        let word = if index < 8 && seed <= 2 {
            words[index]
        } else {
            words[next(words.len())]
        };
        let starts = left == 0;
        if starts {
            left = 6 + next(8);
        }
        left -= 1;
        if starts {
            text.push_str(&word[..1].to_uppercase());
            text.push_str(&word[1..]);
        } else {
            text.push_str(word);
        }
        if index + 1 == count || left == 0 {
            text.push('.');
            left = 0;
        } else if left > 2 && next(7) == 0 {
            text.push(',');
        }
        if index + 1 < count {
            text.push(' ');
        }
    }
    text
}
