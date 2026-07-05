pub mod mapper;

use ethrex_common::types::{AccountUpdate, Block};
use ethrex_vm::backends::BlockExecutionResult;
use std::io;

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

        // We emit the serialized block to stdout using the Firehose printer.
        // It outputs: FIRE BLOCK <block_num> <flash_block_idx> <block_hash> <prev_num> <prev_hash> <lib_num> <timestamp_unix_nano> <payload_base64>
        let mut stdout = io::stdout();
        firehose_tracer::printer::print_block_to_firehose(
            &mut stdout,
            pb_block,
            0, // lib_num (Last Irreversible Block) - simplified for now
            0, // printed_flash_block_index
        );
    }
}
