# ADR-0051: One download manager decides when and how every download runs

- **Date:** 2026-12-31
- **Decider:** product owner
- **Amends:** ADR-0038 (when a download may happen)
- **Amended by:** ADR-0055 (the engine may send and collect email requests)

## Context

Weather, tides, currents, charts, the time zone file and the magnetic model are all downloaded, each by
its own code on the thread that asked. A server's pacing holds only within one download, a pending
download is forgotten when the process stops, and nothing knows what the connection costs. The crew
wants downloads that wait for a usable connection and start by themselves, and that can be restricted:
for example no chart downloads during an ocean race, while weather and currents keep coming.

## Options

1. **Each component does its own**, sharing only helper code. No component can see the others'
   requests, so limits per server and per connection cannot hold.
2. **A generic file downloader** (an address in, a file out). A forecast is found, indexed and asked in
   hundreds of small requests and imported as it arrives, which this cannot express.
3. **A manager in `engine` of two layers**: a gate that every request passes, and a queue of jobs. A
   component keeps what to ask and how to store it; the manager decides when it runs.

## Decision

Option 3. It needs no new dependency.

- **Request gate.** Every HTTP request of the engine passes one gate. Per server it limits how many
  are in flight and how close together they start, and it retries what can pass.
- **Job queue.** Jobs are kept in the data directory and survive a restart. A job has a kind, a
  category, a request and a state, and says why when it waits. Clients of `engine-api` add, list,
  pause, resume, cancel and follow jobs. One process per data directory runs the queue.
- **Asking.** A download happens only when something asks for it: a request through `engine-api`, or
  the crew's configuration saying what to download under which conditions. Out of the box nothing is
  configured to download. This replaces "nothing downloads unasked" read as "only by hand"
  (ADR-0038); its other rules stand.
- **Connection classes.** The crew marks a connection *free*, *metered* or *expensive*. A platform's
  hint may propose a class but a router's uplink cannot be seen, so a connection that is not marked
  starts nothing by itself.
- **Rules.** Configuration allows, limits or pauses categories of jobs under conditions: the
  connection class and situations the crew switches on. When several apply, the most restrictive wins.
  A job started by hand runs, and is told which rule it overrides.
- **Email requests** (Saildocs) may be jobs in the queue, waiting to be sent and for their reply. They
  do not pass the gate, and the engine sends no mail.

## Consequences

- A new download is a new job kind; it gets pacing, retry, pause and the connection rules with it.
- Scheduled and automatic jobs run only while an engine runs.
- A phone that suspends the app stops the queue; downloading in the background there is separate work.
- Jobs must be made of steps that can be asked again, so that a stopped one continues.

## Revisit when

A platform's own background download service has to do the transfers, or a source needs a sign-in.
