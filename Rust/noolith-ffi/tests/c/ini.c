/*
 * The config reader through the C interface.
 *
 *   ini <file>        prints the file as `noolith-parity ini` does (Rust/parity.sh's ini dump)
 *   ini --host <dir>  reads <dir>/main.ltx through host files (an include, a missing one), and
 *                     changes it: what it prints is checked by the tests
 */
#include "noolith.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static NoolithStr str(const char* text)
{
    NoolithStr s = {text, strlen(text)};
    return s;
}

static void escape(NoolithStr text)
{
    for (size_t i = 0; i < text.size; ++i)
    {
        char c = text.data[i];
        if (c == '\r') fputs("\\r", stdout);
        else if (c == '\n') fputs("\\n", stdout);
        else if (c == '\\') fputs("\\\\", stdout);
        else putchar(c);
    }
}

static void each_line(void* user, NoolithStr name, NoolithStr value, bool has_value)
{
    (void)user;
    escape(name);
    if (has_value)
    {
        putchar('=');
        escape(value);
    }
    putchar('\n');
}

typedef struct Sections
{
    char** names;
    size_t* sizes;
    size_t count;
} Sections;

static void each_section(void* user, NoolithStr name)
{
    Sections* sections = (Sections*)user;
    sections->names = realloc(sections->names, (sections->count + 1) * sizeof(char*));
    sections->sizes = realloc(sections->sizes, (sections->count + 1) * sizeof(size_t));
    sections->names[sections->count] = malloc(name.size + 1);
    memcpy(sections->names[sections->count], name.data, name.size);
    sections->sizes[sections->count] = name.size;
    sections->count++;
}

static void dump(const NoolithIni* ini)
{
    Sections sections = {0};
    printf("sections %u\n", noolith_ini_section_count(ini));
    noolith_ini_each_section(ini, each_section, &sections);
    for (size_t i = 0; i < sections.count; ++i)
    {
        NoolithStr name = {sections.names[i], sections.sizes[i]};
        putchar('[');
        escape(name);
        printf("] %u\n", noolith_ini_line_count(ini, name));
        noolith_ini_each_line(ini, name, each_line, NULL);
        free(sections.names[i]);
    }
    free(sections.names);
    free(sections.sizes);
}

/* ---- --host: the host's files are a folder, read by the program itself ---- */

static char folder[4096];

static bool host_read(void* user, NoolithStr path, NoolithBuffer* out)
{
    char full[8192];
    snprintf(full, sizeof full, "%s/%.*s", folder, (int)path.size, path.data);
    (void)user;
    FILE* file = fopen(full, "rb");
    if (!file) return false;
    char bytes[65536];
    size_t size = fread(bytes, 1, sizeof bytes, file);
    fclose(file);
    NoolithStr got = {bytes, size};
    noolith_buffer_set(out, got);
    return true;
}

static void host_list(void* user, NoolithStr in, NoolithStr mask, NoolithEachStr each, void* each_user)
{
    (void)user;
    printf("list %.*s %.*s\n", (int)in.size, in.data, (int)mask.size, mask.data);
    each(each_user, str("b.ltx"));
    each(each_user, str("a.ltx"));
}

static void show(const NoolithIni* ini, const char* section, const char* line)
{
    NoolithStr value;
    if (noolith_ini_read_string(ini, str(section), str(line), &value))
        printf("%s.%s = '%.*s'\n", section, line, (int)value.size, value.data);
    else
        printf("%s.%s missing\n", section, line);
}

static int host(const char* dir)
{
    snprintf(folder, sizeof folder, "%s", dir);
    NoolithFiles files = {NULL, host_read, host_list};
    NoolithIni* ini = noolith_ini_open(str("main.ltx"), &files);
    if (!ini)
    {
        printf("failed: %.*s\n", (int)noolith_last_error().size, noolith_last_error().data);
        return 1;
    }
    NoolithStr name = noolith_ini_file_name(ini);
    printf("file %.*s\n", (int)name.size, name.data);
    dump(ini);
    show(ini, "child", "inherited");
    show(ini, "CHILD", "own");
    show(ini, "child", "none");
    show(ini, "nowhere", "x");
    printf("exist %d %d %d %d\n", noolith_ini_section_exist(ini, str("Child")), noolith_ini_section_exist(ini, str("nowhere")),
        noolith_ini_line_exist(ini, str("child"), str("own")), noolith_ini_line_exist(ini, str("child"), str("none")));
    NoolithStr line_name, line_value;
    bool has_value;
    for (int i = -1; i < 4; ++i)
    {
        if (noolith_ini_read_line(ini, str("child"), i, &line_name, &line_value, &has_value))
            printf("line %d: %.*s '%.*s' %d\n", i, (int)line_name.size, line_name.data, (int)line_value.size, line_value.data, has_value);
        else
            printf("line %d: none\n", i);
    }

    NoolithIni* copy = noolith_ini_copy(ini);
    noolith_ini_write_string(copy, str("child"), str("own"), str("changed"));
    noolith_ini_write_string(copy, str("made"), str("k"), str("v"));
    noolith_ini_remove_line(copy, str("child"), str("inherited"));
    noolith_ini_free(ini);
    show(copy, "child", "own");
    show(copy, "made", "k");
    show(copy, "child", "inherited");
    printf("bool %d %d %d %d\n", noolith_ini_is_bool(str("On")), noolith_ini_is_bool(str("yes")), noolith_ini_is_bool(str("1")), noolith_ini_is_bool(str("off")));
    noolith_ini_free(copy);

    NoolithIni* parsed = noolith_ini_parse(str("[s]\nx = 1 ; comment\n#include \"a.ltx\"\n"), str(""), &files);
    dump(parsed);
    noolith_ini_free(parsed);

    printf("null %d %u\n", noolith_ini_section_exist(NULL, str("x")), noolith_ini_line_count(NULL, str("x")));
    NoolithStr error = noolith_last_error();
    printf("error %.*s\n", (int)error.size, error.data);
    printf("version %u %d\n", noolith_version(), NOOLITH_VERSION);
    return 0;
}

int main(int argc, char** argv)
{
    if (argc == 3 && strcmp(argv[1], "--host") == 0)
        return host(argv[2]);
    if (argc != 2)
    {
        fprintf(stderr, "ini <file> | ini --host <dir>\n");
        return 2;
    }
    NoolithStr path = {argv[1], strlen(argv[1])};
    NoolithIni* ini = noolith_ini_open_disk(path);
    dump(ini);
    noolith_ini_free(ini);
    return 0;
}
