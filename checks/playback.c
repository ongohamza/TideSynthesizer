/* Run inside Wine against the distributed Windows DLL. */
#include <clap/entry.h>
#include <clap/ext/gui.h>
#include <clap/ext/params.h>
#include <clap/factory/plugin-factory.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>

#define REQUIRE(x)                                                             \
  do {                                                                         \
    if (!(x)) {                                                                \
      fprintf(stderr, "Playback check failed at line %d: %s\n", __LINE__, #x); \
      exit(1);                                                                 \
    }                                                                          \
  } while (0)
enum { BLOCK = 240, RATE = 48000, STEADY = 4800 };
static const clap_event_header_t *queued[8];
static unsigned count;
static uint32_t CLAP_ABI size(const clap_input_events_t *q) { return count; }
static const clap_event_header_t *CLAP_ABI get(const clap_input_events_t *q,
                                               uint32_t i) {
  return queued[i];
}
static bool CLAP_ABI push(const clap_output_events_t *q,
                          const clap_event_header_t *e) {
  return true;
}
static void CLAP_ABI noop(const clap_host_t *h) {}
static bool CLAP_ABI resize(const clap_host_t *h, uint32_t w, uint32_t height) {
  return false;
}
static bool CLAP_ABI show_request(const clap_host_t *h) { return false; }
static void CLAP_ABI closed(const clap_host_t *h, bool destroyed) {}
static const clap_host_gui_t gui_host = {noop, resize, show_request,
                                         show_request, closed};
static const void *CLAP_ABI ext(const clap_host_t *h, const char *id) {
  return strcmp(id, CLAP_EXT_GUI) == 0 ? &gui_host : NULL;
}
static const clap_host_t host = {CLAP_VERSION_INIT,
                                 NULL,
                                 "Tide playback test",
                                 "Tide",
                                 "",
                                 "1",
                                 ext,
                                 noop,
                                 noop,
                                 noop};
static const clap_plugin_t *p;
static float left[BLOCK], right[BLOCK];
static int64_t clock_frames;
static void block(void) {
  float *channels[] = {left, right};
  clap_audio_buffer_t audio = {.data32 = channels, .channel_count = 2};
  clap_input_events_t in = {NULL, size, get};
  clap_output_events_t out = {NULL, push};
  clap_process_t process = {.steady_time = clock_frames,
                            .frames_count = BLOCK,
                            .audio_outputs = &audio,
                            .audio_outputs_count = 1,
                            .in_events = &in,
                            .out_events = &out};
  for (int i = 0; i < BLOCK; i++)
    left[i] = right[i] = NAN;
  REQUIRE(p->process(p, &process) != CLAP_PROCESS_ERROR);
  for (int i = 0; i < BLOCK; i++)
    REQUIRE(isfinite(left[i]) && fabs(left[i]) <= 1 && isfinite(right[i]) &&
            fabs(left[i] - right[i]) < 1e-6);
  clock_frames += BLOCK;
  count = 0;
}
static clap_event_note_t note(int type, int key, int time) {
  clap_event_note_t n = {
      .header = {sizeof(n), time, CLAP_CORE_EVENT_SPACE_ID, type, 0},
      .note_id = key,
      .port_index = 0,
      .channel = 0,
      .key = key,
      .velocity = 1.0};
  return n;
}
static double magnitude(const float *s, double hz) {
  double a = 0, b = 0;
  for (int i = 0; i < STEADY; i++) {
    double angle = 6.283185307179586 * hz * i / RATE;
    a += s[i] * sin(angle);
    b += s[i] * cos(angle);
  }
  return 2 * hypot(a, b) / STEADY;
}
static void record(float *s) {
  for (int i = 0; i < STEADY; i += BLOCK) {
    block();
    memcpy(s + i, left, sizeof(left));
  }
}
static void embedded_editor(void) {
  const clap_plugin_gui_t *gui = p->get_extension(p, CLAP_EXT_GUI);
  REQUIRE(gui && gui->is_api_supported(p, CLAP_WINDOW_API_WIN32, false));
  HWND parent =
      CreateWindowA("STATIC", "Tide host check", WS_OVERLAPPEDWINDOW, -3200,
                    -3200, 800, 600, NULL, NULL, GetModuleHandle(NULL), NULL);
  REQUIRE(parent && gui->create(p, CLAP_WINDOW_API_WIN32, false));
  uint32_t width = 0, height = 0;
  REQUIRE(gui->get_size(p, &width, &height) && width >= 300 && height >= 250);
  clap_window_t window = {.api = CLAP_WINDOW_API_WIN32, .win32 = parent};
  REQUIRE(gui->set_parent(p, &window) && gui->show(p));
  ShowWindow(parent, SW_SHOWNOACTIVATE);
  bool visible = false;
  for (int i = 0; i < 150 && !visible; i++) {
    MSG msg;
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) {
      TranslateMessage(&msg);
      DispatchMessage(&msg);
    }
    HWND child = GetWindow(parent, GW_CHILD);
    RECT rect;
    visible = child && IsWindowVisible(child) && GetClientRect(child, &rect) &&
              rect.right >= 300 && rect.bottom >= 250;
    Sleep(10);
  }
  REQUIRE(visible);
  printf("Embedded Win32 editor %u x %u\n", width, height);
  gui->hide(p);
  gui->destroy(p);
  DestroyWindow(parent);
}
/* Send each factory patch through the plugin's parameter automation interface.
 */
static void patches(const clap_plugin_params_t *params) {
  FILE *f = fopen("patch-test.txt", "r");
  REQUIRE(f);
  const char *names[] = {"Wavetable position", "Attack", "Release",
                         "Low-pass cutoff", "Master level"};
  const double lo[] = {0, 1, 5, 80, 0}, hi[] = {1, 500, 1500, 18000, 1};
  clap_param_info_t knobs[5];
  bool found[5] = {0};
  for (unsigned i = 0; i < params->count(p); i++) {
    clap_param_info_t info;
    REQUIRE(params->get_info(p, i, &info));
    for (int k = 0; k < 5; k++)
      if (!strcmp(info.name, names[k])) {
        knobs[k] = info;
        found[k] = true;
      }
  }
  for (int k = 0; k < 5; k++)
    REQUIRE(found[k]);
  int index = 0;
  double v[5];
  while (fscanf(f, "%lf %lf %lf %lf %lf", &v[0], &v[1], &v[2], &v[3], &v[4]) ==
         5) {
    clap_event_param_value_t events[5];
    for (int k = 0; k < 5; k++) {
      REQUIRE(v[k] >= lo[k] && v[k] <= hi[k]);
      double norm = (v[k] - lo[k]) / (hi[k] - lo[k]);
      events[k] = (clap_event_param_value_t){
          .header = {sizeof(events[k]), 0, CLAP_CORE_EVENT_SPACE_ID,
                     CLAP_EVENT_PARAM_VALUE, 0},
          .param_id = knobs[k].id,
          .cookie = knobs[k].cookie,
          .note_id = -1,
          .port_index = -1,
          .channel = -1,
          .key = -1,
          .value = knobs[k].min_value +
                   norm * (knobs[k].max_value - knobs[k].min_value)};
      queued[count++] = &events[k].header;
    }
    for (int j = 0; j < 8; j++)
      block();
    clap_event_note_t on = note(CLAP_EVENT_NOTE_ON, 69, 0),
                      off = note(CLAP_EVENT_NOTE_OFF, 69, 0);
    queued[count++] = &on.header;
    /* A 5 ms RMS envelope measures articulation in the actual rendered note. */
    double rms[405] = {0};
    for (int j = 0; j < 405; j++) {
      if (j == 110)
        queued[count++] = &off.header;
      block();
      for (int i = 0; i < BLOCK; i++)
        rms[j] += left[i] * left[i] / BLOCK;
      rms[j] = sqrt(rms[j]);
    }
    double sustain = 0;
    for (int j = 100; j < 110; j++)
      sustain += rms[j] / 10;
    REQUIRE(sustain > .002 && rms[404] < .0001);
    int attack = 0, release = 0;
    while (attack < 109 && rms[attack] < sustain * .5)
      attack++;
    while (release < 294 && rms[110 + release] > sustain * .5)
      release++;
    queued[count++] = &on.header;
    for (int j = 0; j < 105; j++)
      block();
    float samples[STEADY];
    record(samples);
    double sum = 0, amps[5];
    for (int h = 0; h < 5; h++) {
      amps[h] = magnitude(samples, 440.0 * (h + 1));
      sum += amps[h];
    }
    REQUIRE(sum > .002);
    printf("patch %d %.6f %.6f %.6f", index++, log1p(attack * 5) / 6,
           log1p(release * 5) / 7, sustain * 5);
    for (int h = 0; h < 5; h++)
      printf(" %.6f", amps[h] / sum);
    puts("");
    queued[count++] = &off.header;
    for (int j = 0; j < 310; j++)
      block();
  }
  REQUIRE(feof(f) && index > 0);
  fclose(f);
}
int main(int argc, char **argv) {
  REQUIRE(argc == 2);
  HMODULE dll = LoadLibraryA(argv[1]);
  REQUIRE(dll);
  const clap_plugin_entry_t *entry =
      (const void *)GetProcAddress(dll, "clap_entry");
  REQUIRE(entry && entry->init(argv[1]));
  const clap_plugin_factory_t *factory =
      entry->get_factory(CLAP_PLUGIN_FACTORY_ID);
  REQUIRE(factory);
  p = factory->create_plugin(factory, &host, "org.tide-instruments.wavetable");
  REQUIRE(p && p->init(p));
  const clap_plugin_params_t *params = p->get_extension(p, CLAP_EXT_PARAMS);
  REQUIRE(params);
  clap_param_info_t shape = {0};
  bool found = false;
  for (unsigned i = 0; i < params->count(p); i++) {
    clap_param_info_t info;
    REQUIRE(params->get_info(p, i, &info));
    if (!strcmp(info.name, "Wavetable position")) {
      shape = info;
      found = true;
    }
  }
  REQUIRE(found && p->activate(p, RATE, BLOCK, BLOCK) &&
          p->start_processing(p));
  block();
  for (int i = 0; i < BLOCK; i++)
    REQUIRE(fabs(left[i]) < 1e-7);
  clap_event_note_t on = note(CLAP_EVENT_NOTE_ON, 69, 64);
  queued[count++] = &on.header;
  block();
  for (int i = 0; i <= 64; i++)
    REQUIRE(fabs(left[i]) < 1e-7);
  float samples[STEADY];
  for (int frame = 0; frame <= 6; frame++) {
    clap_event_param_value_t pos = {
        .header = {sizeof(pos), 0, CLAP_CORE_EVENT_SPACE_ID,
                   CLAP_EVENT_PARAM_VALUE, 0},
        .param_id = shape.id,
        .cookie = shape.cookie,
        .note_id = -1,
        .port_index = -1,
        .channel = -1,
        .key = -1,
        .value = shape.min_value +
                 (shape.max_value - shape.min_value) * frame / 6.0};
    queued[count++] = &pos.header;
    for (int j = 0; j < 20; j++)
      block();
    record(samples);
    double partial[5], sum = 0;
    for (int h = 0; h < 5; h++) {
      partial[h] = magnitude(samples, 440.0 * (h + 1));
      sum += partial[h];
    }
    REQUIRE(partial[0] > .012);
    if (frame == 0)
      REQUIRE(partial[2] / sum < .01);
    if (frame == 6)
      REQUIRE(partial[2] / sum > .10);
    printf("frame %d", frame);
    for (int h = 0; h < 5; h++)
      printf(" %.6f", partial[h] / sum);
    puts("");
  }
  clap_event_note_t second = note(CLAP_EVENT_NOTE_ON, 60, 0);
  queued[count++] = &second.header;
  for (int j = 0; j < 10; j++)
    block();
  record(samples);
  REQUIRE(magnitude(samples, 440) > .012 &&
          magnitude(samples, 261.6256) > .012);
  clap_event_note_t off1 = note(CLAP_EVENT_NOTE_OFF, 69, 0),
                    off2 = note(CLAP_EVENT_NOTE_OFF, 60, 0);
  queued[count++] = &off1.header;
  queued[count++] = &off2.header;
  block();
  double energy = 0;
  for (int i = 0; i < BLOCK; i++)
    energy += left[i] * left[i];
  REQUIRE(energy > .00001);
  for (int j = 0; j < 80; j++)
    block();
  for (int i = 0; i < BLOCK; i++)
    REQUIRE(fabs(left[i]) < 1e-6);
  patches(params);
  p->stop_processing(p);
  p->deactivate(p);
  embedded_editor();
  p->destroy(p);
  entry->deinit();
  FreeLibrary(dll);
  puts("Passed stereo audio, timed note-on, pitch, morph automation, chord and "
       "release");
  return 0;
}
