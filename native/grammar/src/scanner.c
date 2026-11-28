#include "tree_sitter/parser.h"
#include <stdbool.h>
#include <stddef.h>

// A fenced block can contain any number of lines, including heading markers.
// The scanner can look ahead to a closing fence while keeping it out of the body token.
void *tree_sitter_monapad_external_scanner_create(void) { return NULL; }
void tree_sitter_monapad_external_scanner_destroy(void *payload) { (void)payload; }
unsigned tree_sitter_monapad_external_scanner_serialize(void *payload, char *buffer) {
    (void)payload; (void)buffer; return 0;
}
void tree_sitter_monapad_external_scanner_deserialize(void *payload, const char *buffer, unsigned length) {
    (void)payload; (void)buffer; (void)length;
}

static bool horizontal_space(int32_t c) {
    return c == ' ' || c == '\t' || c == 0x00a0 || c == 0x3000;
}

bool tree_sitter_monapad_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid) {
    (void)payload;
    if (!valid[0] || lexer->lookahead != '\n') return false;
    lexer->result_symbol = 0;
    do {
        lexer->advance(lexer, false);
        lexer->mark_end(lexer);
        while (horizontal_space(lexer->lookahead)) lexer->advance(lexer, false);
        unsigned ticks = 0;
        while (ticks < 3 && lexer->lookahead == '`') {
            lexer->advance(lexer, false);
            ticks++;
        }
        if (ticks == 3) {
            while (horizontal_space(lexer->lookahead)) lexer->advance(lexer, false);
            if (lexer->lookahead == '\n' || lexer->eof(lexer)) return true;
        }
        while (lexer->lookahead != '\n' && !lexer->eof(lexer)) lexer->advance(lexer, false);
        lexer->mark_end(lexer);
    } while (!lexer->eof(lexer));
    return true;
}
