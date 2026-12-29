# How each number is measured

mintop takes a reading once a second and its charts cover the last minute. On a narrow chart each column keeps its highest value, so a short spike doesn't disappear. Freezing the view stops the display while readings continue behind it.

A dash or a gap means there was no reading. Counters that only go up also need two readings before they can show a rate, so the first second is always blank.

## CPU

Percentages are a share of the whole machine. Linux leaves out idle time and time spent waiting for disks. Frequency is the average across the processors that can be read, and on macOS it can be the advertised speed. Linux also shows the hottest CPU sensor it can read, and adds up the package power counters where they are available.

## RAM

Memory in use is the total minus what the system says is available.

For each task, Linux uses PSS, which splits shared pages between the processes that share them. Reading PSS is slow, so mintop refreshes it every 12 readings, or sooner when a process changes by at least 1 MiB and 1%. It serves the oldest requests first and aims to spend no more than 20 ms on them each time, so a very busy machine can lag behind.

A `~` marks resident memory instead: resident size on macOS, working set on Windows, and any Linux process whose PSS can't be read. Adding those up can count shared pages more than once.

## Apps and processes

Processes are grouped into an app when they share a parent, an executable and an owner. Two separate launches stay separate.

## Disks and network

Linux lists physical drives, counts a volume mounted twice once, and prefers a physical network card in the overview. Windows and macOS list every mounted volume and count its traffic once.

TCP per process, on Linux, counts the bytes seen on connections mintop is allowed to read, without loopback. Older kernels don't report sent bytes, so mintop uses acknowledged bytes there. UDP isn't counted, and neither is a connection that starts and ends between two readings.

## GPUs

Each adapter keeps its own history and its own memory peak. Tasks adds up dedicated memory across adapters and shows the busiest one for activity. Shared RAM never counts as dedicated GPU memory.

Some drivers report how busy the card is without saying who is using it. The GPU page tells you when that happens.

| System | Where the numbers come from |
| --- | --- |
| Linux, AMD and Intel | The kernel's graphics devices. AMD also reports load and memory through sysfs. A program with several open handles to one card is counted once |
| NVIDIA on Linux and Windows | NVIDIA's own NVML library, loaded while running if it is there. Memory the driver reserves for itself is left out |
| Jetson | The board's load, clock and temperature sensors. Its built in GPU uses system RAM |
| Windows | DXGI finds the adapters and Windows performance counters report activity and memory for each process |
| macOS | IOKit. Load and memory depend on what the driver publishes, and there are no numbers for single processes |

No GPU at all is fine. CPU, RAM, disks and network keep working.
