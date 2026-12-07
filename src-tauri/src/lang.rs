//! A quick guess of the programming language of a snippet.
//!
//! The guess only helps the model and shows a badge in the UI, so it is a
//! simple score over telltale tokens, not a parser. `None` means "not sure".

struct Rule {
    language: &'static str,
    /// (token, weight). A token matches if the code contains it.
    tokens: &'static [(&'static str, u32)],
}

const RULES: &[Rule] = &[
    Rule {
        language: "PHP",
        tokens: &[
            ("<?php", 10),
            ("$this->", 4),
            ("->", 1),
            ("echo ", 1),
            ("function ", 1),
            ("namespace ", 1),
            ("=> $", 2),
            ("public function", 2),
            ("::class", 2),
        ],
    },
    Rule {
        language: "Blade",
        tokens: &[
            ("@if(", 3),
            ("@if (", 3),
            ("@foreach", 4),
            ("@endforeach", 5),
            ("@endif", 5),
            ("{{ $", 4),
            ("@extends(", 5),
            ("@section(", 4),
            ("{!! ", 3),
        ],
    },
    Rule {
        language: "Python",
        tokens: &[
            ("def ", 3),
            ("elif ", 4),
            ("self.", 2),
            ("import ", 1),
            ("from ", 1),
            ("print(", 1),
            ("__init__", 4),
            ("None", 1),
            ("True", 1),
            (" in range(", 4),
            ("lambda ", 2),
            ("):\n", 2),
        ],
    },
    Rule {
        language: "TypeScript",
        tokens: &[
            (": string", 4),
            (": number", 4),
            (": boolean", 4),
            ("interface ", 3),
            ("type ", 1),
            ("as const", 4),
            ("=> ", 1),
            ("const ", 1),
            ("export ", 1),
            ("<T>", 3),
            ("readonly ", 2),
        ],
    },
    Rule {
        language: "JavaScript",
        tokens: &[
            ("const ", 2),
            ("let ", 2),
            ("=> ", 2),
            ("function ", 1),
            ("console.log", 4),
            ("document.", 4),
            ("require(", 3),
            ("===", 2),
            ("async ", 1),
            ("await ", 1),
            ("module.exports", 4),
        ],
    },
    Rule {
        language: "Rust",
        tokens: &[
            ("fn ", 3),
            ("let mut ", 5),
            ("impl ", 3),
            ("pub fn", 4),
            ("::", 1),
            ("&mut ", 3),
            ("println!", 5),
            ("Option<", 2),
            ("Result<", 2),
            ("match ", 1),
            ("use std::", 5),
        ],
    },
    Rule {
        language: "Go",
        tokens: &[
            ("package main", 6),
            ("func ", 3),
            (":= ", 3),
            ("fmt.", 4),
            ("err != nil", 6),
            ("go func", 4),
            ("chan ", 2),
        ],
    },
    Rule {
        language: "Java",
        tokens: &[
            ("public class", 4),
            ("public static void main", 6),
            ("System.out.", 6),
            ("private ", 1),
            ("new ", 1),
            ("@Override", 4),
            ("import java.", 6),
            ("String[]", 3),
        ],
    },
    Rule {
        language: "Kotlin",
        tokens: &[
            ("fun ", 4),
            ("val ", 2),
            ("var ", 1),
            ("println(", 2),
            ("data class", 5),
            ("?.let", 4),
        ],
    },
    Rule {
        language: "C#",
        tokens: &[
            ("using System", 6),
            ("Console.Write", 6),
            ("namespace ", 1),
            ("public class", 2),
            ("{ get; set; }", 6),
            ("var ", 1),
            ("async Task", 5),
        ],
    },
    Rule {
        language: "C++",
        tokens: &[
            ("#include", 3),
            ("std::", 5),
            ("cout <<", 5),
            ("<iostream>", 6),
            ("nullptr", 4),
            ("template<", 4),
            ("template <", 4),
        ],
    },
    Rule {
        language: "C",
        tokens: &[
            ("#include", 3),
            ("printf(", 3),
            ("<stdio.h>", 6),
            ("malloc(", 4),
            ("int main(", 2),
            ("scanf(", 4),
        ],
    },
    Rule {
        language: "SQL",
        tokens: &[
            ("SELECT ", 4),
            ("select ", 2),
            (" FROM ", 3),
            (" from ", 1),
            ("WHERE ", 3),
            ("INSERT INTO", 6),
            ("UPDATE ", 2),
            ("JOIN ", 3),
            ("GROUP BY", 5),
            ("CREATE TABLE", 6),
        ],
    },
    Rule {
        language: "HTML",
        tokens: &[
            ("<!DOCTYPE", 8),
            ("<html", 6),
            ("<div", 3),
            ("</div>", 3),
            ("<span", 2),
            ("class=\"", 2),
            ("<a href", 3),
            ("<p>", 2),
        ],
    },
    Rule {
        language: "CSS",
        tokens: &[
            ("{\n  ", 1),
            ("color:", 3),
            ("margin:", 3),
            ("padding:", 3),
            ("display:", 3),
            ("@media", 5),
            ("px;", 3),
            ("font-size:", 4),
        ],
    },
    Rule {
        language: "Bash",
        tokens: &[
            ("#!/bin/bash", 10),
            ("#!/usr/bin/env bash", 10),
            ("echo ", 2),
            ("fi\n", 4),
            ("then\n", 3),
            ("$1", 2),
            ("export ", 1),
            ("sudo ", 3),
            ("| grep", 4),
        ],
    },
    Rule {
        language: "Ruby",
        tokens: &[
            ("def ", 2),
            ("end\n", 2),
            ("puts ", 4),
            ("attr_accessor", 6),
            (".each do", 6),
            ("require '", 4),
        ],
    },
    Rule {
        language: "Dart",
        tokens: &[
            ("void main()", 4),
            ("Widget build", 8),
            ("final ", 1),
            ("@override", 2),
            ("setState(", 6),
        ],
    },
];

/// Return the most likely language, or `None` when no rule is convincing.
pub fn guess(code: &str) -> Option<&'static str> {
    if code.trim().is_empty() {
        return None;
    }
    let mut best: Option<(&'static str, u32)> = None;
    for rule in RULES {
        let score: u32 = rule
            .tokens
            .iter()
            .filter(|(token, _)| code.contains(token))
            .map(|(_, weight)| weight)
            .sum();
        if score > best.map(|(_, s)| s).unwrap_or(0) {
            best = Some((rule.language, score));
        }
    }
    best.filter(|(_, score)| *score >= 4).map(|(lang, _)| lang)
}

#[cfg(test)]
mod tests {
    use super::guess;

    #[test]
    fn python() {
        let code = "def tambah(a, b):\n    return a + b\n\nfor i in range(3):\n    print(i)\n";
        assert_eq!(guess(code), Some("Python"));
    }

    #[test]
    fn javascript() {
        let code = "const total = items.reduce((a, b) => a + b, 0);\nconsole.log(total);";
        assert_eq!(guess(code), Some("JavaScript"));
    }

    #[test]
    fn typescript() {
        let code = "interface User {\n  name: string;\n  age: number;\n}\nexport const u: User = { name: 'a', age: 1 };";
        assert_eq!(guess(code), Some("TypeScript"));
    }

    #[test]
    fn php() {
        let code = "<?php\n$total = $harga * $qty;\necho $total;";
        assert_eq!(guess(code), Some("PHP"));
    }

    #[test]
    fn php_without_open_tag() {
        let code = "public function handle()\n{\n    return $this->repo->find($id);\n}";
        assert_eq!(guess(code), Some("PHP"));
    }

    #[test]
    fn blade() {
        let code = "@foreach ($posts as $post)\n  <h2>{{ $post->title }}</h2>\n@endforeach";
        assert_eq!(guess(code), Some("Blade"));
    }

    #[test]
    fn rust() {
        let code = "fn main() {\n    let mut x = 5;\n    println!(\"{x}\");\n}";
        assert_eq!(guess(code), Some("Rust"));
    }

    #[test]
    fn go() {
        let code = "package main\n\nimport \"fmt\"\n\nfunc main() {\n\tx := 3\n\tfmt.Println(x)\n}";
        assert_eq!(guess(code), Some("Go"));
    }

    #[test]
    fn java() {
        let code = "public class Main {\n  public static void main(String[] args) {\n    System.out.println(\"hi\");\n  }\n}";
        assert_eq!(guess(code), Some("Java"));
    }

    #[test]
    fn csharp() {
        let code = "using System;\nclass P { static void Main() { Console.WriteLine(\"hi\"); } }";
        assert_eq!(guess(code), Some("C#"));
    }

    #[test]
    fn cpp_and_c() {
        assert_eq!(
            guess("#include <iostream>\nint main() { std::cout << 1; }"),
            Some("C++")
        );
        assert_eq!(
            guess("#include <stdio.h>\nint main() { printf(\"%d\", 1); }"),
            Some("C")
        );
    }

    #[test]
    fn sql() {
        let code = "SELECT nama, SUM(total) FROM orders WHERE status = 'paid' GROUP BY nama;";
        assert_eq!(guess(code), Some("SQL"));
    }

    #[test]
    fn html_css_bash() {
        assert_eq!(
            guess("<div class=\"card\">\n  <p>Halo</p>\n</div>"),
            Some("HTML")
        );
        assert_eq!(
            guess(".card {\n  padding: 8px;\n  color: red;\n}"),
            Some("CSS")
        );
        assert_eq!(
            guess("#!/bin/bash\nif [ -z \"$1\" ]; then\n  echo kosong\nfi\n"),
            Some("Bash")
        );
    }

    #[test]
    fn unknown_or_empty() {
        assert_eq!(guess(""), None);
        assert_eq!(guess("   \n"), None);
        assert_eq!(guess("hello world"), None);
    }
}
