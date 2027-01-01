# How each number is measured

mintop takes a reading once a second and the charts cover the last minute. When a chart is too narrow to fit them all, each column keeps its highest value, because otherwise a short spike would just disappear. Freezing the view stops the display while readings continue behind it.

A dash or a gap means there was no reading. Counters that only go up need two readings before they can show a rate, which is why the first second is always blank.

## CPU

Percentages are a share of the whole machine. Linux leaves out idle time and time spent waiting for disks. Frequency is the average across the processors that can be read. On macOS it can be the advertised speed instead. Linux also shows the hottest CPU sensor it can find.

The watts come from energy counters in the processor itself. Linux adds up the packages and only lets root read them. macOS gives the energy of the CPU cores, without the rest of the chip. Windows passes on the processor's own meter when the machine has one.

## RAM

Memory in use is the total minus what the system says is available.

For each task, linux uses PSS, which splits shared pages between the processes that share them. Reading PSS is slow, which is why mintop only refreshes it every 12 readings, or sooner when a process changes by at least 1 MiB and 1%. The oldest requests go first and it tries to spend no more than 20 ms on them each time, so on a very busy machine it can lag behind.

Linux only lets you read the PSS of your own processes, and browsers lock some of theirs away on top of that. Those get a `~`, which means it's resident memory instead. If you add those up, shared pages get counted more than once. Root can read the PSS of everything. Right after the start you see a few more of them, until mintop has been through the whole list once.

macOS uses the physical footprint, which is the number Activity Monitor shows. Windows uses the private working set, like its Task Manager. Neither counts shared pages twice.

## Apps and processes

Processes are grouped into an app when they share a parent, an executable and an owner. Two separate launches stay separate.

## Disks and network

Linux lists physical drives, counts a volume mounted twice once, and prefers a physical network card in the overview. Windows and macOS list every mounted volume and count its traffic once.

Traffic for each process never includes loopback, so a program talking to another one on the same machine shows nothing. The rest depends on the system:

| System | How it's counted |
| --- | --- |
| linux | TCP, from the kernel's own list of connections, for the processes you're allowed to read. A connection that starts and ends between two readings is missed. Older kernels don't report sent bytes, there it uses acknowledged bytes |
| linux as root | TCP and UDP. mintop puts small counters into the kernel that see every packet of every socket, however short it lived. They disappear together with mintop, even when it gets killed. A process that has already ended by the time of the reading is listed once as exited |
| windows as administrator | TCP and UDP, from the events the windows kernel writes for each packet |
| macOS | TCP and UDP, from the same kernel statistics Activity Monitor and `nettop` use |

Data that had to be sent twice counts twice when mintop runs as root. When two processes share one socket, the traffic goes to the one that holds it at the time of the reading.

## GPUs

Each adapter keeps its own history and its own memory peak. Tasks adds up dedicated memory across adapters and shows the busiest one for activity. Shared RAM never counts as dedicated GPU memory.

Some drivers report how busy the card is without saying who is using it. The GPU page tells you when that happens.

| System | Where the numbers come from |
| --- | --- |
| linux, AMD and intel | The kernel's graphics devices. AMD also reports load and memory through sysfs. A program with several open handles to one card is counted once |
| nvidia on linux and windows | NVIDIA's own NVML library, loaded while running if it is there. Memory the driver reserves for itself is left out |
| moore threads | Their own MTML library, loaded while running if it is there. It knows nothing about single processes. Nobody has tried this on a real card yet, so please report what you get |
| jetson | The board's load, clock and temperature sensors. Its built in GPU uses system RAM |
| windows | DXGI finds the adapters and windows performance counters report activity and memory for each process. For an integrated GPU that's the RAM it borrowed |
| macOS | IOKit for the whole card, as far as the driver publishes it. Memory for each process is the graphics part of its footprint, and activity is the GPU time the driver adds up for it |

Apple never documented its network, GPU and energy counters. mintop checks the shape of every answer, so if a new macOS changes one, you get a dash and not a wrong number.

No GPU at all is fine. CPU, RAM, disks and network keep working.
