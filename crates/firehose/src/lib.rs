pub mod mapper;

use ethrex_common::types::{AccountUpdate, Block};
use ethrex_vm::backends::BlockExecutionResult;
use std::io;

/// How many blocks behind head the advertised LIB trails. A block's finality
/// depth is a property of the chain, so this is a constant -- see `emit_block`.
const LIB_DEPTH: u64 = 200;

pub struct EthrexFirehoseAdapter;

impl Default for EthrexFirehoseAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl EthrexFirehoseAdapter {
    pub fn new() -> Self {
        Self
    }

    /// Primary entry point to emit a block to the Firehose stdout format
    pub fn emit_block(
        &mut self,
        block: &Block,
        execution_result: &BlockExecutionResult,
        _account_updates: &[AccountUpdate],
    ) {
        // Map the ethrex block execution details into the Firehose Protobuf.
        let pb_block = mapper::map_block(block, execution_result);

        let number = pb_block.number;
        // Deterministic LIB: derive it purely from the block number, never from
        // per-session state. With the Firehose store on a persistent volume (see
        // docker-compose `--data-dir=/data/firehose-data`), the one-block files an
        // earlier LIB points at are still on disk after a restart, so the hub can
        // anchor its forkdb to them. Deriving the LIB from a per-process floor
        // instead would emit the *same* block with a *different* LIB across
        // restarts, writing conflicting one-block files that wedge the
        // merger/relayer ("too many unlinkable blocks") and crash the reader
        // (SIGPIPE -> exit 101). Do not reintroduce a session floor.
        let lib_num = number.saturating_sub(LIB_DEPTH);

        // We emit the serialized block to stdout using the Firehose printer.
        // It outputs: FIRE BLOCK <block_num> <flash_block_idx> <block_hash> <prev_num> <prev_hash> <lib_num> <timestamp_unix_nano> <payload_base64>
        let mut stdout = io::stdout();
        firehose_tracer::printer::print_block_to_firehose(
            &mut stdout,
            pb_block,
            lib_num,
            0, // printed_flash_block_index
        );
    }
}
