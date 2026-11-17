/* The HUD's helpers through the interface. Usage: hud <motion>... */
#include "noolith.h"

#include <stdio.h>
#include <string.h>

static void print_name(void* user, NoolithStr text)
{
    (void)user;
    printf(" %.*s", (int)text.size, text.data);
}

int main(int argc, char** argv)
{
    for (int i = 1; i < argc; ++i)
    {
        NoolithStr motion = {argv[i], strlen(argv[i])};
        printf("%s:", argv[i]);
        noolith_hud_each_motion_variant(motion, print_name, NULL);
        printf("\n");
    }
    return 0;
}
