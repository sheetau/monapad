((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(js|javascript|jsx)(\\s|$)")
  (#set! injection.language "JavaScript"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(ts|typescript)(\\s|$)")
  (#set! injection.language "TypeScript"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(tsx)(\\s|$)")
  (#set! injection.language "TSX"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(json)(\\s|$)")
  (#set! injection.language "JSON"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(jsonc)(\\s|$)")
  (#set! injection.language "JSONC"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(css)(\\s|$)")
  (#set! injection.language "CSS"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(py|python)(\\s|$)")
  (#set! injection.language "Python"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(bash|sh|shell|zsh)(\\s|$)")
  (#set! injection.language "Shell Script"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(c)(\\s|$)")
  (#set! injection.language "C"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(cpp|c[+][+])(\\s|$)")
  (#set! injection.language "C++"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(rust|rs)(\\s|$)")
  (#set! injection.language "Rust"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(go|golang)(\\s|$)")
  (#set! injection.language "Go"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(yml|yaml)(\\s|$)")
  (#set! injection.language "YAML"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(md|markdown)(\\s|$)")
  (#set! injection.language "Markdown"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(html)(\\s|$)")
  (#set! injection.language "HTML"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(scss|sass)(\\s|$)")
  (#set! injection.language "SCSS"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(less)(\\s|$)")
  (#set! injection.language "Less"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(xml|svg)(\\s|$)")
  (#set! injection.language "XML"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(powershell|ps1)(\\s|$)")
  (#set! injection.language "PowerShell"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(bat|cmd)(\\s|$)")
  (#set! injection.language "Batch"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(sql)(\\s|$)")
  (#set! injection.language "SQL"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(csharp|cs|c#)(\\s|$)")
  (#set! injection.language "C#"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(java)(\\s|$)")
  (#set! injection.language "Java"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(php)(\\s|$)")
  (#set! injection.language "PHP"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(ruby|rb)(\\s|$)")
  (#set! injection.language "Ruby"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(dockerfile|docker)(\\s|$)")
  (#set! injection.language "Dockerfile"))

((fenced_block (open_fence) @_label (code_body) @injection.content)
  (#match? @_label "^\\s*`{3}\\s*(ini|properties)(\\s|$)")
  (#set! injection.language "INI"))
