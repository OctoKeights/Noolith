/* Prints what libtheora makes of a video, for comparing with the Rust port
   (examples/dump.rs prints the same from the port). See compare.sh.

     dump <file> <post-processing level> [seed]

   The file is an Ogg file; its first Theora stream is decoded. With a seed (not 0), the
   packets are damaged first: bits flipped, packets cut short or emptied. */
#include <ogg/ogg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <theora/theoradec.h>

static unsigned int state;

static unsigned int next(void) {
  state = state * 1664525u + 1013904223u;
  return state >> 8;
}

static unsigned int hash_bytes(unsigned int h, const unsigned char *data, long size) {
  long i;
  for (i = 0; i < size; i++) {
    h ^= data[i];
    h *= 16777619u;
  }
  return h;
}

typedef struct {
  unsigned char *data;
  long size;
} packet_bytes;

static packet_bytes *packets;
static long packet_count, packet_room;

static void add_packet(const unsigned char *data, long size) {
  if (packet_count == packet_room) {
    packet_room = packet_room * 2 + 64;
    packets = realloc(packets, (size_t)packet_room * sizeof(*packets));
  }
  packets[packet_count].data = malloc((size_t)size + 1);
  memcpy(packets[packet_count].data, data, (size_t)size);
  packets[packet_count].size = size;
  packet_count++;
}

/* Every page of the file, the first stream whose first packet is a Theora header. */
static void demux(const unsigned char *bytes, long size) {
  ogg_sync_state sync;
  ogg_stream_state stream;
  ogg_page page;
  int have_stream = 0, serial = 0, got;
  ogg_sync_init(&sync);
  memcpy(ogg_sync_buffer(&sync, size), bytes, (size_t)size);
  ogg_sync_wrote(&sync, size);
  while ((got = ogg_sync_pageout(&sync, &page)) != 0) {
    ogg_packet packet;
    if (got < 0) continue;
    if (!have_stream) {
      ogg_stream_state probe;
      ogg_packet first;
      if (!ogg_page_bos(&page)) continue;
      ogg_stream_init(&probe, ogg_page_serialno(&page));
      ogg_stream_pagein(&probe, &page);
      if (!(ogg_stream_packetpeek(&probe, &first) == 1 && first.bytes >= 7 && first.packet[0] == 0x80 && memcmp(first.packet + 1, "theora", 6) == 0)) {
        ogg_stream_clear(&probe);
        continue;
      }
      stream = probe;
      serial = ogg_page_serialno(&page);
      have_stream = 1;
    } else if (ogg_page_serialno(&page) == serial) {
      ogg_stream_pagein(&stream, &page);
    } else {
      continue;
    }
    while (ogg_stream_packetout(&stream, &packet) == 1) add_packet(packet.packet, packet.bytes);
  }
  if (have_stream) ogg_stream_clear(&stream);
  ogg_sync_clear(&sync);
}

static void damage(void) {
  long i;
  int headers = state % 4 == 0; /* every fourth seed goes for the headers */
  state ^= (unsigned int)packet_count * 2654435761u; /* and no two videos are damaged alike */
  for (i = 0; i < packet_count; i++) {
    unsigned int r = next() % 100;
    unsigned int flips = 0, f;
    if (packets[i].size == 0) continue;
    if (i < 3) {
      if (headers) {
        if (r < 50) {
          flips = next() % 4;
          flips += 1;
        }
      } else if (r < 2) flips = 1;
    } else if (r < 30) {
      flips = next() % 3;
      flips += 1;
    } else if (r == 98) {
      packets[i].size = 0;
    } else if (r == 99) {
      packets[i].size = (long)(next() % (unsigned int)packets[i].size);
    }
    for (f = 0; f < flips; f++) {
      unsigned int at = next() % (unsigned int)packets[i].size;
      unsigned int bit = next() % 8;
      packets[i].data[at] ^= (unsigned char)(1u << bit);
    }
  }
}

static void stripe(void *ctx, th_ycbcr_buffer buffer, int y0, int yend) {
  unsigned int *h = ctx;
  int row;
  (void)buffer;
  *h = hash_bytes(*h, (const unsigned char *)&y0, 0);
  *h = (*h ^ (unsigned int)y0) * 16777619u;
  *h = (*h ^ (unsigned int)yend) * 16777619u;
  /* The rows the callback is told are ready, of the luma plane. */
  for (row = y0 * 8; row < yend * 8 && row < buffer[0].height; row++)
    *h = hash_bytes(*h, buffer[0].data + (ptrdiff_t)row * buffer[0].stride, buffer[0].width);
}

static void print_bytes(const char *what, const char *data, long size) {
  long i;
  printf("%s %ld ", what, size);
  for (i = 0; i < size; i++) printf("%02x", (unsigned char)data[i]);
  printf("\n");
}

int main(int argc, char **argv) {
  FILE *file;
  unsigned char *bytes;
  long size, i, first_data;
  int pp_level, ret = 0, value, frame;
  th_info info;
  th_comment comment;
  th_setup_info *setup = NULL;
  th_dec_ctx *decoder;
  unsigned int stripes = 2166136261u;
  th_stripe_callback callback;
  if (argc < 3) {
    fprintf(stderr, "usage: dump <file> <post-processing level> [seed]\n");
    return 2;
  }
  file = fopen(argv[1], "rb");
  if (!file) return 2;
  fseek(file, 0, SEEK_END);
  size = ftell(file);
  fseek(file, 0, SEEK_SET);
  bytes = malloc((size_t)size + 1);
  if (fread(bytes, 1, (size_t)size, file) != (size_t)size) return 2;
  fclose(file);
  pp_level = atoi(argv[2]);
  state = argc > 3 ? (unsigned int)strtoul(argv[3], NULL, 10) : 0;

  demux(bytes, size);
  printf("packets %ld\n", packet_count);
  if (state != 0) damage();

  th_info_init(&info);
  th_comment_init(&comment);
  first_data = packet_count;
  for (i = 0; i < packet_count; i++) {
    ogg_packet p;
    memset(&p, 0, sizeof(p));
    p.packet = packets[i].size ? packets[i].data : NULL;
    p.bytes = packets[i].size;
    p.b_o_s = i == 0;
    p.granulepos = -1;
    p.packetno = i;
    printf("is %d %d\n", th_packet_isheader(&p), th_packet_iskeyframe(&p));
    ret = th_decode_headerin(&info, &comment, &setup, &p);
    printf("headerin %d\n", ret);
    if (ret <= 0) {
      first_data = i;
      break;
    }
  }
  printf("info %d.%d.%d %ux%u %ux%u+%u+%u %u/%u %u/%u %d %d %d %d %d\n", info.version_major, info.version_minor, info.version_subminor,
         info.frame_width, info.frame_height, info.pic_width, info.pic_height, info.pic_x, info.pic_y, info.fps_numerator, info.fps_denominator,
         info.aspect_numerator, info.aspect_denominator, (int)info.colorspace, (int)info.pixel_fmt, info.target_bitrate, info.quality,
         info.keyframe_granule_shift);
  if (comment.vendor) print_bytes("vendor", comment.vendor, (long)strlen(comment.vendor));
  for (i = 0; i < comment.comments; i++) print_bytes("comment", comment.user_comments[i], comment.comment_lengths[i]);
  {
    /* The functions a program makes comments of its own with. */
    th_comment made;
    th_comment_init(&made);
    th_comment_add(&made, "TITLE=first");
    th_comment_add_tag(&made, "Artist", "someone");
    th_comment_add(&made, "title=second");
    th_comment_add(&made, "TITLES=not this");
    printf("made %d %d %s %s %s %d %s\n", made.comments, th_comment_query_count(&made, "title"), th_comment_query(&made, "Title", 0),
           th_comment_query(&made, "TITLE", 1), th_comment_query(&made, "artist", 0), th_comment_query(&made, "TITLE", 2) == NULL, made.user_comments[1]);
    th_comment_clear(&made);
    printf("version %s %06x\n", th_version_string(), (unsigned int)th_version_number());
  }
  printf("encoders %d\n", th_comment_query_count(&comment, "ENCODER"));
  if (th_comment_query(&comment, "encoder", 0)) print_bytes("encoder", th_comment_query(&comment, "encoder", 0), (long)strlen(th_comment_query(&comment, "encoder", 0)));
  if (ret != 0 || setup == NULL) {
    printf("no decoder\n");
    return 0;
  }
  /* A damaged header can describe a frame of gigabytes, which both sides then decode alike,
     for minutes: it is the caller's to refuse those, and this caller does. */
  if ((ogg_int64_t)info.frame_width * info.frame_height > ((ogg_int64_t)1 << 24)) {
    printf("too large\n");
    return 0;
  }
  decoder = th_decode_alloc(&info, setup);
  if (!decoder) {
    printf("no decoder\n");
    return 0;
  }
  th_decode_ctl(decoder, TH_DECCTL_GET_PPLEVEL_MAX, &value, sizeof(value));
  printf("pplevel max %d", value);
  printf(" set %d", th_decode_ctl(decoder, TH_DECCTL_SET_PPLEVEL, &pp_level, sizeof(pp_level)));
  value = 8;
  printf(" bad %d\n", th_decode_ctl(decoder, TH_DECCTL_SET_PPLEVEL, &value, sizeof(value)));
  callback.ctx = &stripes;
  callback.stripe_decoded = stripe;
  th_decode_ctl(decoder, TH_DECCTL_SET_STRIPE_CB, &callback, sizeof(callback));
  frame = 0;
  for (i = first_data; i < packet_count; i++, frame++) {
    ogg_packet p;
    ogg_int64_t granpos = -7;
    th_ycbcr_buffer picture;
    int pli;
    memset(&p, 0, sizeof(p));
    p.packet = packets[i].size ? packets[i].data : NULL;
    p.bytes = packets[i].size;
    p.granulepos = -1;
    p.packetno = i;
    if (frame == 20) {
      /* The post-processing level changed on the way, and the position set as after a seek. */
      ogg_int64_t to = ((ogg_int64_t)3 << info.keyframe_granule_shift) + 2;
      value = (pp_level + 3) % 8;
      printf("ctl %d", th_decode_ctl(decoder, TH_DECCTL_SET_PPLEVEL, &value, sizeof(value)));
      printf(" %d\n", th_decode_ctl(decoder, TH_DECCTL_SET_GRANPOS, &to, sizeof(to)));
    }
    ret = th_decode_packetin(decoder, &p, &granpos);
    printf("frame %d %d %d %lld %lld %.6f %08x", frame, th_packet_iskeyframe(&p), ret, (long long)granpos, (long long)th_granule_frame(decoder, granpos),
           th_granule_time(decoder, granpos), stripes);
    if (ret >= 0) {
      th_decode_ycbcr_out(decoder, picture);
      for (pli = 0; pli < 3; pli++) {
        unsigned int h = 2166136261u;
        int row;
        for (row = 0; row < picture[pli].height; row++) h = hash_bytes(h, picture[pli].data + (ptrdiff_t)row * picture[pli].stride, picture[pli].width);
        printf(" %dx%d %08x", picture[pli].width, picture[pli].height, h);
      }
    }
    printf("\n");
  }
  th_decode_free(decoder);
  th_setup_free(setup);
  th_comment_clear(&comment);
  th_info_clear(&info);
  return 0;
}
