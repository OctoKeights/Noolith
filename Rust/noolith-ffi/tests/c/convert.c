/* The converter through the interface.
   Usage: convert identify <folder>... | convert status <data dir> <0|1> | convert steps
          | convert run <install folder> <out dir> <steps> [<pattern>] */
#include "noolith.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define S(s) (int)(s).size, (s).data

static NoolithStr str(const char* text)
{
    NoolithStr s = {text, strlen(text)};
    return s;
}

static void print_install(void* user, const NoolithGameInstall* i)
{
    (void)user;
    printf("  %.*s: game %d edition %d store %d (%.*s, %.*s, %.*s) patch [%.*s] root %.*s fsgame %.*s\n", S(i->name), i->game, i->edition, i->store, S(i->game_name),
        S(i->edition_name), S(i->store_name), S(i->patch), S(i->root), S(i->fsgame));
}

static void print_status(void* user, const NoolithDataStatus* s)
{
    (void)user;
    printf("  state %d outdated %08x converter [%.*s] source changed %d\n", s->state, s->outdated_steps, S(s->converter), s->source_changed);
}

static void print_step(void* user, const NoolithStepReport* s)
{
    (void)user;
    printf("  %.*s: %zu converted, %zu failed, %llu bytes, %zu errors\n", S(s->name), s->converted, s->failed, (unsigned long long)s->bytes_out, s->error_count);
    for (size_t i = 0; i < s->error_count && i < 3; ++i)
    {
        printf("    %.*s\n", S(s->errors[i]));
    }
}

static void count_warning(void* user, NoolithStr text)
{
    (void)text;
    ++*(size_t*)user;
}

typedef struct Progress
{
    size_t calls;
    size_t last_done, last_total;
    char step[64];
} Progress;

static void on_progress(void* user, NoolithStr step, size_t done, size_t total)
{
    Progress* p = user;
    ++p->calls;
    p->last_done = done;
    p->last_total = total;
    size_t n = step.size < sizeof p->step - 1 ? step.size : sizeof p->step - 1;
    memcpy(p->step, step.data, n);
    p->step[n] = 0;
}

int main(int argc, char** argv)
{
    if (argc >= 2 && strcmp(argv[1], "identify") == 0)
    {
        for (int i = 2; i < argc; ++i)
        {
            printf("%s:\n", argv[i]);
            if (!noolith_identify_install(str(argv[i]), print_install, NULL))
            {
                printf("  none\n");
            }
        }
    }
    else if (argc >= 4 && strcmp(argv[1], "status") == 0)
    {
        noolith_data_status(str(argv[2]), argv[3][0] == '1', print_status, NULL);
        printf("converted from %d\n", noolith_converted_from(str(argv[2]), print_install, NULL));
    }
    else if (argc >= 2 && strcmp(argv[1], "steps") == 0)
    {
        for (int b = 0; b < 9; ++b)
        {
            NoolithStr name = noolith_step_name(1u << b);
            printf("step %d [%.*s] back %u\n", b, S(name), noolith_step_from_name(name));
        }
        printf("unknown %u, version [%.*s], physics %d\n", noolith_step_from_name(str("no such step")), S(noolith_converter_version()), noolith_physics_version());
        NoolithConversionOptions o;
        noolith_conversion_options_init(&o);
        printf("options steps %08x pattern [%.*s] levels %zu glb %d enhance %d threads %u\n", o.steps, S(o.pattern), o.level_count, o.write_glb, o.enhance_textures, o.threads);
    }
    else if (argc >= 5 && strcmp(argv[1], "run") == 0)
    {
        NoolithConversionOptions o;
        noolith_conversion_options_init(&o);
        o.steps = (uint32_t)strtoul(argv[4], NULL, 0);
        if (argc > 5)
        {
            o.pattern = str(argv[5]);
        }
        o.threads = 2;
        Progress progress;
        memset(&progress, 0, sizeof progress);
        NoolithConversionHost host = {&progress, on_progress, NULL};
        NoolithConversionReport* report = noolith_convert(str(argv[2]), str(argv[3]), &o, &host);
        if (!report)
        {
            NoolithStr error = noolith_last_error();
            printf("failed: %.*s\n", S(error));
        }
        else
        {
            size_t failed = noolith_conversion_report_each_step(report, print_step, NULL);
            size_t warnings = 0;
            size_t counted = noolith_conversion_report_each_warning(report, count_warning, &warnings);
            printf("failed %zu, warnings %zu (%zu), seconds %d, progress %d\n", failed, counted, warnings, noolith_conversion_report_seconds(report) >= 0.0, progress.calls > 0);
            noolith_conversion_report_free(report);
        }
    }
    else
    {
        return 2;
    }
    printf("done\n");
    return 0;
}
