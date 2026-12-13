# tandem 2.4 configuration reference

Every option tandem 2.4 reads from `tandem.toml` or the environment.


### `broker_url`

Default: `amqp://localhost:5672`.

Where the broker listens.


### `prefetch`

Default: `10`.

How many messages a consumer takes at once.


### `retry.max_attempts`

Default: `5`.

Deliveries before a message goes to the dead-letter queue.


### `max_message_bytes`

Default: `524288`.

The largest message tandem accepts, in bytes. The default is 512 KB; it can be raised to at most 16777216 (16 MB).


### `retry.backoff`

Default: `exponential`.

`fixed` or `exponential`.


### `retry.base_delay_ms`

Default: `200`.

The first retry delay.


### `dead_letter.queue`

Default: `dlq`.

Where messages go after the last attempt.


### `log.level`

Default: `info`.

`debug`, `info`, `warning` or `error`.


### `log.format`

Default: `text`.

`text` or `json`.


### `metrics.port`

Default: `9464`.

Prometheus metrics endpoint port; 0 turns it off.


### `shutdown.drain_seconds`

Default: `30`.

How long to wait for in-flight messages on shutdown.


### `tls.enabled`

Default: `false`.

Use TLS to the broker.


### `tls.ca_file`

Default: `(none)`.

CA bundle for the broker's certificate.


### `scheduler.timezone`

Default: `UTC`.

Time zone for scheduled jobs.


### `consumer.concurrency`

Default: `4`.

Worker threads per consumer process.


### `producer.compression`

Default: `none`.

`none`, `gzip` or `zstd`.


### `telemetry.enabled`

Default: `false`.

Send anonymous usage statistics. Off by default since 2.3; nothing is sent unless this is true.
