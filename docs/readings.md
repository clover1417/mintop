# How each number is measured

mintop takes a reading once a second and the charts cover the last minute. When a chart is too narrow to fit them all, each column keeps its highest value, because otherwise a short spike would just disappear. Freezing the view stops the display while readings continue behind it.

A dash or a gap means there was no reading. Counters that only go up need two readings before they can show a rate, which is why the first second is always blank.

## CPU

Percentages are a share of the whole machine. Linux leaves out idle time and time spent waiting for disks. Frequency is the average across the processors that can be read. On macOS it can be the advertised speed instead. Linux also shows the hottest CPU sensor it can find, plus the total of the package power counters if there are any.

## RAM

Memory in use is the total minus what the system says is available.

For each task, linux uses PSS, which splits shared pages between the processes that share them. Reading PSS is slow, which is why mintop only refreshes it every 12 readings, or sooner when a process changes by at least 1 MiB and 1%. The oldest requests go first and it tries to spend no more than 20 ms on them each time, so on a very busy machine it can lag behind.

With a `~` it's resident memory instead. That's what you get on macOS and on windows (where it's called the working set), and on linux when PSS can't be read. If you add those up, shared pages get counted more than once.

## Apps and processes

Processes are grouped into an app when they share a parent, an executable and an owner. Two separate launches stay separate.

## Disks and network

Linux lists physical drives, counts a volume mounted twice once, and prefers a physical network card in the overview. Windows and macOS list every mounted volume and count its traffic once.

TCP per process, on linux, counts the bytes seen on connections mintop is allowed to read, without loopback. Older kernels don't report sent bytes, there it uses acknowledged bytes. UDP isn't counted. Neither is a connection that starts and ends between two readings.

## GPUs

Each adapter keeps its own history and its own memory peak. Tasks adds up dedicated memory across adapters and shows the busiest one for activity. Shared RAM never counts as dedicated GPU memory.

Some drivers report how busy the card is without saying who is using it. The GPU page tells you when that happens.

| System | Where the numbers come from |
| --- | --- |
| linux, AMD and intel | The kernel's graphics devices. AMD also reports load and memory through sysfs. A program with several open handles to one card is counted once |
| nvidia on linux and windows | NVIDIA's own NVML library, loaded while running if it is there. Memory the driver reserves for itself is left out |
| jetson | The board's load, clock and temperature sensors. Its built in GPU uses system RAM |
| windows | DXGI finds the adapters and windows performance counters report activity and memory for each process |
| macOS | IOKit. Load and memory depend on what the driver publishes, and there are no numbers for single processes |

No GPU at all is fine. CPU, RAM, disks and network keep working.
