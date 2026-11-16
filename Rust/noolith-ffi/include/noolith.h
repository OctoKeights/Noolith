/*
 * noolith.h: the game core's C interface (Rust/noolith-ffi), which Unreal links.
 * See docs/RUST_REWRITE.md, "Stage 7: the C interface".
 *
 * - Plain functions named noolith_<part>_<what> over opaque handles. A handle is given back
 *   with its _free; one handed out by another keeps what it needs alive, so handles may be
 *   freed in any order.
 * - Text is bytes (NoolithStr), as the games have them: Windows-1251 or UTF-8. Paths on disk
 *   are UTF-8. Text coming out lives in the handle it came from until the next call on that
 *   handle that gives text: copy it straight away. Text handed to a callback lives for the
 *   call.
 * - A function that can fail returns false or a null handle; noolith_last_error() says why
 *   (per thread).
 * - Positions are X-Ray's: left-handed, Y up, metres.
 */
#ifndef NOOLITH_H
#define NOOLITH_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* The interface's version: changes when a function or struct here changes. */
#define NOOLITH_VERSION 1
uint32_t noolith_version(void);

/* ---- the conventions ------------------------------------------------------------------- */

/* Bytes: text as the games have it, or a file's contents. data may be null when size is 0. */
typedef struct NoolithStr
{
    const char* data;
    size_t size;
} NoolithStr;

/* Why the last call on this thread that failed failed (empty if none has). */
NoolithStr noolith_last_error(void);

/* A place for bytes the host hands the core (a file it reads for it): set it with this. */
typedef struct NoolithBuffer NoolithBuffer;
void noolith_buffer_set(NoolithBuffer* buffer, NoolithStr bytes);

/* A list handed out one item at a time. */
typedef void (*NoolithEachStr)(void* user, NoolithStr text);

/* ---- Ini: X-Ray's config reader (CInifile) --------------------------------------------- */

typedef struct NoolithIni NoolithIni;

/* Where a config's #includes are read from: the host's files. */
typedef struct NoolithFiles
{
    void* user;
    /* A file's bytes into out (noolith_buffer_set); false if there is none. Paths use '/'. */
    bool (*read)(void* user, NoolithStr path, NoolithBuffer* out);
    /* The names of the files in a folder matching a wildcard ("*.ltx"), each through each. */
    void (*list)(void* user, NoolithStr folder, NoolithStr mask, NoolithEachStr each, void* each_user);
} NoolithFiles;

/* A config file on disk (a missing file gives an empty config, as X-Ray). */
NoolithIni* noolith_ini_open_disk(NoolithStr path);
/* A config file read through the host's files (files null: includes find nothing). */
NoolithIni* noolith_ini_open(NoolithStr path, const NoolithFiles* files);
/* A config from text, its #includes relative to folder: from disk if files is null. */
NoolithIni* noolith_ini_parse(NoolithStr text, NoolithStr folder, const NoolithFiles* files);
NoolithIni* noolith_ini_new(void);
NoolithIni* noolith_ini_copy(const NoolithIni* ini);
void noolith_ini_free(NoolithIni* ini);

NoolithStr noolith_ini_file_name(const NoolithIni* ini);
bool noolith_ini_section_exist(const NoolithIni* ini, NoolithStr section);
bool noolith_ini_line_exist(const NoolithIni* ini, NoolithStr section, NoolithStr line);
uint32_t noolith_ini_line_count(const NoolithIni* ini, NoolithStr section);
uint32_t noolith_ini_section_count(const NoolithIni* ini);
/* The sections' names, sorted (lower case). */
bool noolith_ini_each_section(const NoolithIni* ini, NoolithEachStr each, void* user);
/* A section's lines in order: name, value, and whether it has one (a line with none is nil
   to the scripts). False if there is no such section. */
typedef void (*NoolithEachLine)(void* user, NoolithStr name, NoolithStr value, bool has_value);
bool noolith_ini_each_line(const NoolithIni* ini, NoolithStr section, NoolithEachLine each, void* user);
/* A line's value; false if the section or the line isn't there, or the line has no value.
   value may be null. */
bool noolith_ini_read_string(const NoolithIni* ini, NoolithStr section, NoolithStr line, NoolithStr* value);
/* The line at index of a section; false if there is none. The out pointers may be null. */
bool noolith_ini_read_line(const NoolithIni* ini, NoolithStr section, int32_t index, NoolithStr* name, NoolithStr* value, bool* has_value);
bool noolith_ini_write_string(NoolithIni* ini, NoolithStr section, NoolithStr line, NoolithStr value);
bool noolith_ini_remove_line(NoolithIni* ini, NoolithStr section, NoolithStr line);
/* X-Ray's true: on, yes, true or 1. */
bool noolith_ini_is_bool(NoolithStr value);

#ifdef __cplusplus
}

/* For C++: a NoolithStr of a string literal or a std::string-like (data(), size()). */
inline NoolithStr noolith_str(const char* text)
{
    size_t size = 0;
    while (text && text[size])
    {
        ++size;
    }
    return NoolithStr{text, size};
}
template <typename T> inline NoolithStr noolith_str(const T& text) { return NoolithStr{text.data(), text.size()}; }
#endif

#endif
