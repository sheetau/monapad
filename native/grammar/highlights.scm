(heading_one (line_text) @title.markup.h1)
(heading_two (line_text) @title.markup.h2)
(heading_three (line_text) @title.markup.h3)
(subtext (line_text) @comment.note)
(quote (line_text) @emphasis)
(bullet) @punctuation.list_marker.markup
(number) @number.list
(inline_code) @text.literal
[(open_fence) (close_fence)] @punctuation.embedded.markup
(code_body) @string.fenced

(heading_one_marker) @title.markup.h1.marker
(heading_two_marker) @title.markup.h2.marker
(heading_three_marker) @title.markup.h3.marker
(subtext_marker) @comment.note.marker
(quote_marker) @emphasis.marker
