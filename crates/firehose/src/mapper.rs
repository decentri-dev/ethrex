use ethrex_common::{
    tracing::CallTraceFrame,
    types::{Block as EthrexBlock, BlockHeader as EthrexBlockHeader, Receipt, Transaction, TxKind, bloom_from_logs},
    U256,
};
use ethrex_crypto::NativeCrypto;
use ethrex_vm::backends::BlockExecutionResult;
use firehose_tracer::pb::sf::ethereum::r#type::v2 as pb;

pub fn map_block(
    block: &EthrexBlock,
    execution_result: &BlockExecutionResult,
) -> pb::Block {
    let header = map_header(&block.header);

    let mut transaction_traces = Vec::with_capacity(block.body.transactions.len());
    let crypto = NativeCrypto;
    
    for (i, tx) in block.body.transactions.iter().enumerate() {
        let trace = if execution_result.traces.len() > i { execution_result.traces[i].as_ref() } else { None };
        let receipt = execution_result.receipts.get(i);
        let gas_used = trace.map(|t| t.gas_used).unwrap_or_default();

        transaction_traces.push(map_transaction(
            i as u32,
            tx,
            trace,
            receipt,
            gas_used,
            &crypto,
        ));
    }

    pb::Block {
        hash: block.hash().as_bytes().to_vec(),
        number: block.header.number,
        size: 0,
        header: Some(header),
        uncles: Vec::new(),
        transaction_traces,
        balance_changes: Vec::new(),
        detail_level: 0,
        ver: 4,
        code_changes: Vec::new(),
        system_calls: Vec::new(),
        withdrawals: Vec::new(),
    }
}

fn map_header(header: &EthrexBlockHeader) -> pb::BlockHeader {
    pb::BlockHeader {
        parent_hash: header.parent_hash.as_bytes().to_vec(),
        uncle_hash: header.ommers_hash.as_bytes().to_vec(),
        coinbase: header.coinbase.as_bytes().to_vec(),
        state_root: header.state_root.as_bytes().to_vec(),
        transactions_root: header.transactions_root.as_bytes().to_vec(),
        receipt_root: header.receipts_root.as_bytes().to_vec(),
        logs_bloom: header.logs_bloom.as_bytes().to_vec(),
        difficulty: Some(map_u256(header.difficulty)),
        number: header.number,
        gas_limit: header.gas_limit,
        gas_used: header.gas_used,
        timestamp: Some(prost_types::Timestamp {
            seconds: header.timestamp as i64,
            nanos: 0,
        }),
        extra_data: header.extra_data.to_vec(),
        mix_hash: header.prev_randao.as_bytes().to_vec(),
        nonce: header.nonce,
        hash: header.hash().as_bytes().to_vec(),
        base_fee_per_gas: header.base_fee_per_gas.map(|v| pb::BigInt { bytes: v.to_be_bytes().to_vec() }),
        withdrawals_root: header.withdrawals_root.map(|h| h.as_bytes().to_vec()).unwrap_or_default(),
        tx_dependency: None,
        parent_beacon_root: header.parent_beacon_block_root.map(|h| h.as_bytes().to_vec()),
        blob_gas_used: header.blob_gas_used,
        excess_blob_gas: header.excess_blob_gas,
        requests_hash: header.requests_hash.map(|h| h.as_bytes().to_vec()),
        slot_number: header.slot_number,
        total_difficulty: None,
    }
}

fn map_transaction(
    index: u32,
    tx: &Transaction,
    trace: Option<&CallTraceFrame>,
    receipt: Option<&Receipt>,
    gas_used: u64,
    crypto: &NativeCrypto,
) -> pb::TransactionTrace {
    let mut calls = Vec::new();
    if let Some(t) = trace {
        flatten_calls(t, 1, 0, &mut calls);
    }
    
    let status = match receipt.map(|r| r.succeeded) {
        Some(true) => pb::TransactionTraceStatus::Succeeded,
        Some(false) => pb::TransactionTraceStatus::Failed,
        None => pb::TransactionTraceStatus::Unknown,
    };

    let tx_type = match tx {
        Transaction::LegacyTransaction(_) => pb::transaction_trace::Type::TrxTypeLegacy,
        Transaction::EIP2930Transaction(_) => pb::transaction_trace::Type::TrxTypeAccessList,
        Transaction::EIP1559Transaction(_) => pb::transaction_trace::Type::TrxTypeDynamicFee,
        Transaction::EIP4844Transaction(_) => pb::transaction_trace::Type::TrxTypeBlob,
        Transaction::EIP7702Transaction(_) => pb::transaction_trace::Type::TrxTypeSetCode,
        Transaction::PrivilegedL2Transaction(_) => pb::transaction_trace::Type::TrxTypeLegacy,
        Transaction::FeeTokenTransaction(_) => pb::transaction_trace::Type::TrxTypeLegacy,
        Transaction::FrameTransaction(_) => pb::transaction_trace::Type::TrxTypeLegacy,
    };

    let (v, r, s) = match tx {
        Transaction::LegacyTransaction(t) => {
            let mut buf = t.v.to_big_endian();
            let start = buf.iter().position(|&b| b != 0).unwrap_or(31);
            (buf[start..].to_vec(), t.r, t.s)
        },
        Transaction::EIP2930Transaction(t) => (vec![t.signature_y_parity as u8], t.signature_r, t.signature_s),
        Transaction::EIP1559Transaction(t) => (vec![t.signature_y_parity as u8], t.signature_r, t.signature_s),
        Transaction::EIP4844Transaction(t) => (vec![t.signature_y_parity as u8], t.signature_r, t.signature_s),
        Transaction::EIP7702Transaction(t) => (vec![t.signature_y_parity as u8], t.signature_r, t.signature_s),
        Transaction::FeeTokenTransaction(_) => (vec![], U256::zero(), U256::zero()),
        Transaction::PrivilegedL2Transaction(_) => (vec![], U256::zero(), U256::zero()),
        Transaction::FrameTransaction(_) => (vec![], U256::zero(), U256::zero()),
    };

    let to = match tx.to() {
        TxKind::Call(addr) => addr.as_bytes().to_vec(),
        TxKind::Create => vec![],
    };

    let r_bytes = r.to_big_endian();
    let s_bytes = s.to_big_endian();

    pb::TransactionTrace {
        to,
        nonce: tx.nonce(),
        gas_price: Some(map_u256(tx.gas_price())),
        gas_limit: tx.gas_limit(),
        value: Some(map_u256(tx.value())),
        input: tx.data().to_vec(),
        v,
        r: r_bytes.to_vec(),
        s: s_bytes.to_vec(),
        gas_used,
        r#type: tx_type as i32,
        access_list: vec![],
        max_fee_per_gas: tx.max_fee_per_gas().map(|f| map_u256(U256::from(f))),
        max_priority_fee_per_gas: tx.max_priority_fee().map(|f| map_u256(U256::from(f))),
        index,
        hash: tx.hash().as_bytes().to_vec(),
        from: tx.sender(crypto).unwrap_or_default().as_bytes().to_vec(),
        return_data: trace.map(|t| t.output.to_vec()).unwrap_or_default(),
        public_key: vec![],
        begin_ordinal: 0,
        end_ordinal: 0,
        status: status as i32,
        receipt: receipt.map(|r| map_receipt(r, crypto)),
        calls,
        blob_gas: Some(tx.blob_versioned_hashes().len() as u64 * 131072),
        blob_gas_fee_cap: tx.max_fee_per_blob_gas().map(map_u256),
        blob_hashes: tx.blob_versioned_hashes().into_iter().map(|h| h.as_bytes().to_vec()).collect(),
        set_code_authorizations: vec![],
    }
}

fn map_receipt(receipt: &Receipt, crypto: &NativeCrypto) -> pb::TransactionReceipt {
    let bloom = bloom_from_logs(&receipt.logs, crypto);
    pb::TransactionReceipt {
        state_root: vec![],
        cumulative_gas_used: receipt.cumulative_gas_used,
        logs_bloom: bloom.as_bytes().to_vec(),
        logs: receipt.logs.iter().map(map_log).collect(),
        blob_gas_price: None,
        blob_gas_used: None,
    }
}

fn map_log(log: &ethrex_common::types::Log) -> pb::Log {
    pb::Log {
        address: log.address.as_bytes().to_vec(),
        topics: log.topics.iter().map(|t| t.as_bytes().to_vec()).collect(),
        data: log.data.to_vec(),
        index: 0,
        block_index: 0,
        ordinal: 0,
    }
}

fn flatten_calls(
    trace: &CallTraceFrame,
    depth: u32,
    parent_index: u32,
    out: &mut Vec<pb::Call>,
) {
    let index = out.len() as u32 + 1;
    out.push(pb::Call {
        index,
        parent_index,
        depth,
        call_type: 0, 
        caller: trace.from.as_bytes().to_vec(),
        address: trace.to.as_bytes().to_vec(),
        value: Some(map_u256(trace.value)),
        gas_limit: trace.gas,
        gas_consumed: trace.gas_used,
        return_data: trace.output.to_vec(),
        input: trace.input.to_vec(),
        executed_code: true,
        suicide: false,
        keccak_preimages: std::collections::HashMap::new(),
        storage_changes: vec![],
        balance_changes: vec![],
        nonce_changes: vec![],
        logs: vec![],
        code_changes: vec![],
        gas_changes: vec![],
        begin_ordinal: 0,
        end_ordinal: 0,
        status_failed: trace.error.is_some(),
        status_reverted: trace.revert_reason.is_some(),
        failure_reason: trace.error.clone().unwrap_or_default(),
        state_reverted: trace.error.is_some() || trace.revert_reason.is_some(),
        address_delegates_to: None,
        account_creations: vec![],
    });

    for child in &trace.calls {
        flatten_calls(child, depth + 1, index, out);
    }
}

fn map_u256(val: U256) -> pb::BigInt {
    let bytes = val.to_big_endian();
    let start = bytes.iter().position(|&b| b != 0).unwrap_or(32);
    pb::BigInt {
        bytes: bytes[start..].to_vec(),
    }
}
