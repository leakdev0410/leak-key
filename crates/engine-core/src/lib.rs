pub mod bilingual;
pub mod lexicon;
pub mod phonotactics;
pub mod telex;
pub mod vn_chars;

pub use telex::{Engine, EngineConfig, KeyOutput};
pub use vn_chars::{InputMethod, ToneRule};

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(method: InputMethod, input: &str) -> String {
        let mut eng = Engine::new(EngineConfig {
            method,
            tone_rule: ToneRule::Modern,
            bilingual_auto_restore: true,
            ..EngineConfig::default()
        });
        eng.process_str(input)
    }

    fn eval_classic(input: &str) -> String {
        let mut eng = Engine::new(EngineConfig {
            method: InputMethod::SimpleTelex,
            tone_rule: ToneRule::Classic,
            bilingual_auto_restore: true,
            ..EngineConfig::default()
        });
        eng.process_str(input)
    }

    #[test]
    fn basic_vietnamese_sentences_simple_telex() {
        assert_eq!(
            eval(InputMethod::SimpleTelex, "xin chaof thees giowis"),
            "xin chào thế giới"
        );
        assert_eq!(
            eval(InputMethod::SimpleTelex, "tieengs vieetj raats tuyeetj vowif"),
            "tiếng việt rất tuyệt vời"
        );
        assert_eq!(
            eval(InputMethod::SimpleTelex, "dduwowngf ddi hoaf binhf thuyr khoer"),
            "đường đi hòa bình thủy khỏe"
        );
    }

    #[test]
    fn modern_vs_classic_tone_placement() {
        // Modern (kiểu mới) = dấu trên nguyên âm đầu; Classic (kiểu cũ) = nguyên âm thứ hai.
        assert_eq!(
            eval(InputMethod::SimpleTelex, "hoaf thuyr khoer"),
            "hòa thủy khỏe"
        );
        assert_eq!(eval_classic("hoaf thuyr khoer"), "hoà thuỷ khoẻ");
    }

    #[test]
    fn vietnamese_word_before_colon_or_hyphen_keeps_diacritics() {
        assert_eq!(
            eval(InputMethod::SimpleTelex, "Vis duj: Ghi chus: "),
            "Ví dụ: Ghi chú: "
        );
        assert_eq!(
            eval(InputMethod::SimpleTelex, "tieengs-vieetj "),
            "tiếng-việt "
        );
        // Code / URL / path tokens are still protected.
        assert_eq!(
            eval(InputMethod::SimpleTelex, "https://example.com/vaof rust-lang C:\\vaof "),
            "https://example.com/vaof rust-lang C:\\vaof "
        );
        assert_eq!(
            eval(InputMethod::SimpleTelex, "ys@gmail.com user_name "),
            "ys@gmail.com user_name "
        );
    }

    #[test]
    fn flip_ignores_stale_snapshot_after_extra_delimiter() {
        for extra in [' ', ',', '.'] {
            let mut eng = Engine::new(EngineConfig::default());
            assert_eq!(eng.process_str("this "), "thí ");
            let _ = eng.process_char(extra);
            assert_eq!(eng.flip_last_word(), KeyOutput::PassThrough);
        }
    }

    #[test]
    fn delayed_telex_and_gi_qu_onsets() {
        assert_eq!(
            eval(InputMethod::SimpleTelex, "truongwf duongw duowngf vietj vieetj"),
            "trường dương dường vietj việt"
        );
        assert_eq!(
            eval(InputMethod::SimpleTelex, "gieengs gif giaf quas quar quyenef quyts"),
            "giếng gì già quá quả quyền quýt"
        );
        assert_eq!(
            eval(InputMethod::SimpleTelex, "nguowif tuowi ruowuj khuyeenr khuya"),
            "người tươi rượu khuyển khuya"
        );
    }

    #[test]
    fn double_key_undo_and_uppercase() {
        assert_eq!(
            eval(InputMethod::SimpleTelex, "Vieetj Nam DDoong Duwowng"),
            "Việt Nam Đông Dương"
        );
        assert_eq!(
            eval(InputMethod::SimpleTelex, "xooong pass boss class less"),
            "xoong pass boss class less"
        );
    }

    #[test]
    fn bilingual_mixed_without_switching() {
        assert_eq!(
            eval(
                InputMethod::SimpleTelex,
                "minhf ddang fix bug server bawngf rust"
            ),
            "mình đang fix bug server bằng rust"
        );
        assert_eq!(
            eval(
                InputMethod::SimpleTelex,
                "world window with work was software framework"
            ),
            "world window with work was software framework"
        );
        assert_eq!(
            eval(
                InputMethod::SimpleTelex,
                "struct async await impl cargo test release build"
            ),
            "struct async await impl cargo test release build"
        );
        assert_eq!(
            eval(
                InputMethod::SimpleTelex,
                "hoom nay deploy leen server production or staging"
            ),
            "hôm nay deploy lên server production or staging"
        );
    }

    #[test]
    fn vietnamese_first_no_false_positives() {
        assert_eq!(eval(InputMethod::SimpleTelex, "tooi sex ddi"), "tôi sẽ đi");
        assert_eq!(
            eval(
                InputMethod::SimpleTelex,
                "minhf sex fix bug trong car duwj ans"
            ),
            "mình sẽ fix bug trong cả dự án"
        );
        assert_eq!(eval(InputMethod::SimpleTelex, "xe oo too"), "xe ô tô");
        assert_eq!(
            eval(InputMethod::SimpleTelex, "fix cais max nguoonf"),
            "fix cái mã nguồn"
        );
        assert_eq!(
            eval(
                InputMethod::SimpleTelex,
                "this sinh this duj this nghieemj"
            ),
            "thí sinh thí dụ thí nghiệm"
        );
        assert_eq!(
            eval(InputMethod::SimpleTelex, "mix thuaatj beos us box coong"),
            "mĩ thuật béo ú bõ công"
        );
        assert_eq!(
            eval(InputMethod::SimpleTelex, "ngon quas car nhaf ddi anw"),
            "ngon quá cả nhà đi ăn"
        );
    }

    #[test]
    fn context_aware_ambiguous_words() {
        // Vietnamese context keeps Vietnamese words
        assert_eq!(
            eval(InputMethod::SimpleTelex, "car nhaf ddi oo too max nguoonf"),
            "cả nhà đi ô tô mã nguồn"
        );
        // English context turns ambiguous words back to English
        assert_eq!(eval(InputMethod::SimpleTelex, "safe sex "), "safe sex ");
        assert_eq!(
            eval(
                InputMethod::SimpleTelex,
                "is this my car and it has too many files in git root "
            ),
            "is this my car and it has too many files in git root "
        );
        assert_eq!(
            eval(InputMethod::SimpleTelex, "const var x = max;"),
            "const var x = max;"
        );
    }

    #[test]
    fn instant_flip_and_personal_lexicon() {
        // 1. Mid-word flip: `sex` -> `sẽ` -> flip -> `sex` -> flip -> `sẽ`
        let mut eng = Engine::new(EngineConfig::default());
        assert_eq!(eng.process_str("sex"), "sẽ");
        assert_eq!(
            eng.flip_last_word(),
            KeyOutput::Replace {
                backspaces: 1,
                text: "ex".to_string()
            }
        );
        assert_eq!(
            eng.flip_last_word(),
            KeyOutput::Replace {
                backspaces: 2,
                text: "ẽ".to_string()
            }
        );

        // 2. Post-delimiter flip: `this ` -> `thí ` -> flip -> `this ` -> flip -> `thí `
        let mut eng2 = Engine::new(EngineConfig::default());
        assert_eq!(eng2.process_str("this "), "thí ");
        assert_eq!(
            eng2.flip_last_word(),
            KeyOutput::Replace {
                backspaces: 2,
                text: "is ".to_string()
            }
        );
        assert_eq!(
            eng2.flip_last_word(),
            KeyOutput::Replace {
                backspaces: 3,
                text: "í ".to_string()
            }
        );

        // 3. Flip auto-restored `-st` word back to Vietnamese
        let mut eng3 = Engine::new(EngineConfig::default());
        assert_eq!(eng3.process_str("rust "), "rust ");
        assert_eq!(
            eng3.flip_last_word(),
            KeyOutput::Replace {
                backspaces: 4,
                text: "út ".to_string()
            }
        );

        // 4. Personal lexicon & `-st` toggle
        let mut eng_vi = Engine::new(EngineConfig {
            always_vietnamese: vec!["rust".to_string()],
            auto_restore_st_words: false,
            ..EngineConfig::default()
        });
        assert_eq!(eng_vi.process_str("rust nest "), "rút nét ");

        let mut eng_en = Engine::new(EngineConfig {
            always_english: vec!["this".to_string()],
            ..EngineConfig::default()
        });
        assert_eq!(eng_en.process_str("this "), "this ");
    }

    #[test]
    fn code_url_path_token_guard() {
        assert_eq!(
            eval(
                InputMethod::SimpleTelex,
                "xem https://github.com/rust-lang/rust vaof C:\\Users\\test_user myVarName"
            ),
            "xem https://github.com/rust-lang/rust vào C:\\Users\\test_user myVarName"
        );
        assert_eq!(
            eval(InputMethod::SimpleTelex, "user_name std::vec foo_bar_baz"),
            "user_name std::vec foo_bar_baz"
        );
    }

    #[test]
    fn full_telex_and_vni_modes() {
        assert_eq!(
            eval(InputMethod::Telex, "tuw tuowngr wwf dduwowngf"),
            "tư tưởng wwf đường"
        );
        assert_eq!(
            eval(InputMethod::Vni, "tie6ng1 vie6t5 d9u7o7ng2 ho2a"),
            "tiếng việt đường hòa"
        );
        assert_eq!(
            eval(InputMethod::Vni, "minh2 d9ang fix bug server ba8ng2 rust"),
            "mình đang fix bug server bằng rust"
        );
    }

    #[test]
    fn backspace_sync_and_minimal_diff() {
        let mut eng = Engine::new(EngineConfig::default());
        assert_eq!(eng.process_str("vieet\x08s"), "viế");

        // Verify minimal diff count (`viet` + `e` -> should NOT delete `vi`, only `et` -> 2 backspaces)
        let mut eng2 = Engine::new(EngineConfig::default());
        assert_eq!(eng2.process_char('v'), KeyOutput::PassThrough);
        assert_eq!(eng2.process_char('i'), KeyOutput::PassThrough);
        assert_eq!(eng2.process_char('e'), KeyOutput::PassThrough);
        assert_eq!(eng2.process_char('t'), KeyOutput::PassThrough);
        assert_eq!(
            eng2.process_char('e'),
            KeyOutput::Replace {
                backspaces: 2,
                text: "êt".to_string()
            }
        );
        assert_eq!(
            eng2.process_char('j'),
            KeyOutput::Replace {
                backspaces: 2,
                text: "ệt".to_string()
            }
        );
    }

    #[test]
    fn intuitive_vietnamese_free_marking_and_backspace() {
        // `oă` support
        assert_eq!(
            eval(InputMethod::SimpleTelex, "hoawcj xoawns ngoawjt bawn khoawn"),
            "hoặc xoắn ngoặt băn khoăn"
        );

        // Delayed `d` -> `đ` while keeping English `did`, `dad`, `dead`
        assert_eq!(
            eval(InputMethod::SimpleTelex, "dangd duongdw duowcjd did dad dead "),
            "đang đương được did dad dead "
        );

        // All `ươ` / `uơ` typing orders in SimpleTelex and Full Telex
        assert_eq!(
            eval(
                InputMethod::SimpleTelex,
                "dduwowngf dduwongf dduowngf duongwf nguowif nguwoif tuowi tuwoi ruowuj ruwouj huow thuowr "
            ),
            "đường đường đường dường người người tươi tươi rượu rượu huơ thuở "
        );
        assert_eq!(
            eval(InputMethod::Telex, "ddwongf ngwoif Wngs giwx"),
            "đường người Ứng giữ"
        );

        // Delayed `e` before `nh`/`ch`, delayed tone before circumflex/horn, and shape switching
        assert_eq!(
            eval(
                InputMethod::SimpleTelex,
                "benhej lechej kenhe viejet tieseng muoson nguofwi baawm oow owo"
            ),
            "bệnh lệch kênh việt tiếng muốn người băm ơ ô"
        );

        // Syllable-aware Backspace
        assert_eq!(eval(InputMethod::SimpleTelex, "vieetj\x08c"), "việc");
        assert_eq!(eval(InputMethod::SimpleTelex, "tieengs\x08\x08p"), "tiếp");
        assert_eq!(eval(InputMethod::SimpleTelex, "gias\x08s"), "gí");
        assert_eq!(eval(InputMethod::SimpleTelex, "boo\x08a"), "ba");
        assert_eq!(eval(InputMethod::SimpleTelex, "ddang\x08\x08\x08i"), "đi");
    }

    #[test]
    fn backspace_over_delimiter_reopens_previous_word() {
        let st = InputMethod::SimpleTelex;
        // Plain word, Vietnamese word, and a word missing its tone.
        assert_eq!(eval(st, "chao \x08f"), "chào");
        assert_eq!(eval(st, "tieengs \x08x"), "tiễng");
        assert_eq!(eval(st, "vieet \x08j"), "việt");
        assert_eq!(eval(st, "xin chao \x08\x08\x08\x08\x08o"), "xin o");
        // Punctuation delimiter and mid-sentence editing.
        assert_eq!(eval(st, "xin chao,\x08f"), "xin chào");
        assert_eq!(eval(st, "toi \x08\x08\x08\x08ddi"), "đi");
        // Wrong word: a second delimiter in between means nothing to reopen.
        assert_eq!(eval(st, "chao  \x08f"), "chao f");
        // English words stay English.
        assert_eq!(eval(st, "hello \x08s"), "hellos");
        assert_eq!(eval(InputMethod::Vni, "chao \x082"), "chào");
    }

    #[test]
    fn vietnamese_resumes_after_backspace_from_raw_fallback() {
        // A stray vowel after the coda restores the word to raw text; deleting it must let the
        // remaining keys become Vietnamese again.
        assert_eq!(eval(InputMethod::SimpleTelex, "tieengsa\x08\x08s"), "tiếng");
        assert_eq!(eval(InputMethod::SimpleTelex, "tieengsa\x08\x08\x08\x08\x08\x08\x08\x08tieengs"), "tiếng");
        assert_eq!(eval(InputMethod::Telex, "tieengsa\x08\x08s"), "tiếng");
        assert_eq!(eval(InputMethod::Vni, "tie6ng1a\x08\x081"), "tiếng");
        // A stray digit / camelCase capital that forced raw mode is deleted.
        assert_eq!(eval(InputMethod::SimpleTelex, "viet9\x08ej"), "việt");
        // Still raw when the remaining text is genuinely not Vietnamese.
        assert_eq!(eval(InputMethod::SimpleTelex, "windows\x08s"), "windows");
        assert_eq!(eval(InputMethod::SimpleTelex, "tieengsa\x08s"), eval(InputMethod::SimpleTelex, "tieengss"));
    }

    #[test]
    fn free_marking_accepts_shape_key_after_the_whole_vowel() {
        let st = InputMethod::SimpleTelex;
        assert_eq!(
            eval(st, "chuaw dduaw muaw nuawx giuawx cuawr cuuws luuw xuana tuanaf neues keue "),
            "chưa đưa mưa nữa giữa cửa cứu lưu xuân tuần nếu kêu "
        );
        assert_eq!(eval(InputMethod::Telex, "chuaw cuuws "), "chưa cứu ");
        assert_eq!(eval(InputMethod::Vni, "chua7 cuu71 xuan6 "), "chưa cứu xuân ");
        assert_eq!(eval(st, "ngoeof ngoawfn ngoeof "), "ngoèo ngoằn ngoèo ");
        // `ua` + coda and `qu` are unaffected.
        assert_eq!(eval(st, "quawng quaan xuaats "), "quăng quân xuất ");
    }

    #[test]
    fn abbreviations_place_names_and_prices() {
        let st = InputMethod::SimpleTelex;
        assert_eq!(eval(st, "ddc ddt DDH DDHQG "), "đc đt ĐH ĐHQG ");
        assert_eq!(eval(st, "DDR DDL add dd/mm/yyyy "), "DDR DDL add dd/mm/yyyy ");
        assert_eq!(
            eval(st, "DDawsk Lawsk Hoongf Koong hawks "),
            "Đắk Lắk Hồng Kông hawks "
        );
        assert_eq!(eval(st, "gias 5000dd, 100.000dd "), "giá 5000đ, 100.000đ ");
        assert_eq!(eval(InputMethod::Vni, "5000d9 "), "5000đ ");
        // Missing the tone mark only: keep what is clearly Vietnamese.
        assert_eq!(eval(st, "dduowc vieet "), "đươc viêt ");
    }

    #[test]
    fn plain_english_stays_english() {
        for text in [
            "now I know how to do it ",
            "the end of the day ",
            "more of those things are here ",
            "what can this do ",
            "This is my house. This guy is here ",
            "I don't know how it's done, you're here now ",
            "I like it very much. This car is his ",
        ] {
            assert_eq!(eval(InputMethod::SimpleTelex, text), text);
            assert_eq!(eval(InputMethod::Telex, text), text);
        }
    }

    #[test]
    fn loanwords_do_not_turn_vietnamese_into_english() {
        let st = InputMethod::SimpleTelex;
        assert_eq!(
            eval(st, "team sex lamf, app car nhaf dungf "),
            "team sẽ làm, app cả nhà dùng "
        );
        assert_eq!(eval(st, "server sex restart "), "server sẽ restart ");
        assert_eq!(eval(st, "sao as, anh as "), "sao á, anh á ");
        assert_eq!(eval(st, "xong done. Car nhaf ddi "), "xong done. Cả nhà đi ");
        assert_eq!(eval(st, "max code "), "mã code ");
    }

    #[test]
    fn opening_guess_is_fixed_only_right_after_it() {
        let mut eng = Engine::new(EngineConfig::default());
        assert_eq!(eng.process_str("This i"), "Thí i");
        let _ = eng.process_char('s');
        assert_eq!(
            eng.process_char(' '),
            KeyOutput::Replace {
                backspaces: 3,
                text: "is is ".to_string()
            }
        );
        // The caret may have moved, or the user chose the Vietnamese form: leave the text alone.
        let mut eng = Engine::new(EngineConfig::default());
        let _ = eng.process_str("this ");
        eng.interrupt_word();
        assert_eq!(eng.process_str("are "), "are ");
        assert_eq!(eval(InputMethod::SimpleTelex, "this sinh "), "thí sinh ");
    }

    #[test]
    fn doubled_key_escapes_to_the_english_word() {
        let st = InputMethod::SimpleTelex;
        assert_eq!(eval(st, "thiss carr maxx tooo "), "this car max too ");
        assert_eq!(eval(st, "off miss boss less sooo "), "off miss boss less sooo ");
    }

    #[test]
    fn enter_finishes_the_last_word_like_space() {
        let commit = |keys: &str| {
            let mut eng = Engine::new(EngineConfig::default());
            let _ = eng.process_str(keys);
            eng.commit_before_control_key()
        };
        assert_eq!(
            commit("the end of"),
            KeyOutput::Replace {
                backspaces: 1,
                text: "of".to_string()
            }
        );
        assert_eq!(
            commit("user"),
            KeyOutput::Replace {
                backspaces: 2,
                text: "user".to_string()
            }
        );
        assert_eq!(commit("vieetj"), KeyOutput::PassThrough);
        assert_eq!(commit("hello"), KeyOutput::PassThrough);
        assert_eq!(commit(""), KeyOutput::PassThrough);
    }

    #[test]
    fn vietnamese_only_mode_double_key_undoes_the_mark() {
        let mut eng = Engine::new(EngineConfig {
            bilingual_auto_restore: false,
            ..EngineConfig::default()
        });
        assert_eq!(eng.process_str("ass aaa ddd vieetjj "), "as aa dd viêtj ");
    }

    #[test]
    fn tone_moves_back_after_deleting_the_coda() {
        let st = InputMethod::SimpleTelex;
        assert_eq!(eval(st, "hoanf\x08 "), "hòa ");
        assert_eq!(eval(st, "hoanf\x08ng "), "hoàng ");
    }
}
