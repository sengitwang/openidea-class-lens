//! Bytecode disassembler for the JVM instruction set (chapter 6 of the JVM
//! specification).
//!
//! Renders instructions the way `javap -c` does, but resolves the constant
//! pool into readable names and the local variable table into real variable
//! names, so the listing reads like source.

use std::collections::HashMap;

use crate::classfile::{Code, Constant, ConstantPool};

/// How an instruction reads its operands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Operand {
    None,
    /// A signed byte.
    Byte,
    /// A signed short.
    Short,
    /// A one-byte constant pool index (`ldc`).
    Cp1,
    /// A two-byte constant pool index.
    Cp,
    /// A local variable slot.
    Local,
    /// A local variable slot in a `wide` instruction.
    LocalWide,
    /// A relative branch offset.
    Branch,
    /// A relative branch offset in a wide instruction.
    BranchWide,
    /// A local slot and a signed increment (`iinc`).
    Iinc,
    /// A primitive array type (`newarray`).
    ArrayType,
    /// A constant pool index plus a count (`invokeinterface`).
    Interface,
    /// A constant pool index plus two zero bytes (`invokedynamic`).
    InvokeDynamic,
    /// A constant pool index plus a dimension count (`multianewarray`).
    MultiANewArray,
    TableSwitch,
    LookupSwitch,
    Wide,
}

/// One instruction of the listing.
#[derive(Debug, Clone)]
pub struct Instruction {
    /// The byte offset in the method's code.
    pub offset: u16,
    pub mnemonic: &'static str,
    /// The operands, already rendered.
    pub operands: String,
    /// The line number of the source line this instruction came from.
    pub line: Option<u16>,
}

/// The mnemonic and the operand shape of every opcode.
pub const OPCODES: [(Option<&'static str>, Operand); 256] = build_table();

const fn build_table() -> [(Option<&'static str>, Operand); 256] {
    let mut table: [(Option<&'static str>, Operand); 256] = [(None, Operand::None); 256];

    macro_rules! set {
        ($($op:expr => ($name:expr, $kind:expr);)*) => {
            $(table[$op] = (Some($name), $kind);)*
        };
    }

    set! {
        0x00 => ("nop", Operand::None);
        0x01 => ("aconst_null", Operand::None);
        0x02 => ("iconst_m1", Operand::None);
        0x03 => ("iconst_0", Operand::None);
        0x04 => ("iconst_1", Operand::None);
        0x05 => ("iconst_2", Operand::None);
        0x06 => ("iconst_3", Operand::None);
        0x07 => ("iconst_4", Operand::None);
        0x08 => ("iconst_5", Operand::None);
        0x09 => ("lconst_0", Operand::None);
        0x0a => ("lconst_1", Operand::None);
        0x0b => ("fconst_0", Operand::None);
        0x0c => ("fconst_1", Operand::None);
        0x0d => ("fconst_2", Operand::None);
        0x0e => ("dconst_0", Operand::None);
        0x0f => ("dconst_1", Operand::None);
        0x10 => ("bipush", Operand::Byte);
        0x11 => ("sipush", Operand::Short);
        0x12 => ("ldc", Operand::Cp1);
        0x13 => ("ldc_w", Operand::Cp);
        0x14 => ("ldc2_w", Operand::Cp);
        0x15 => ("iload", Operand::Local);
        0x16 => ("lload", Operand::Local);
        0x17 => ("fload", Operand::Local);
        0x18 => ("dload", Operand::Local);
        0x19 => ("aload", Operand::Local);
        0x1a => ("iload_0", Operand::None);
        0x1b => ("iload_1", Operand::None);
        0x1c => ("iload_2", Operand::None);
        0x1d => ("iload_3", Operand::None);
        0x1e => ("lload_0", Operand::None);
        0x1f => ("lload_1", Operand::None);
        0x20 => ("lload_2", Operand::None);
        0x21 => ("lload_3", Operand::None);
        0x22 => ("fload_0", Operand::None);
        0x23 => ("fload_1", Operand::None);
        0x24 => ("fload_2", Operand::None);
        0x25 => ("fload_3", Operand::None);
        0x26 => ("dload_0", Operand::None);
        0x27 => ("dload_1", Operand::None);
        0x28 => ("dload_2", Operand::None);
        0x29 => ("dload_3", Operand::None);
        0x2a => ("aload_0", Operand::None);
        0x2b => ("aload_1", Operand::None);
        0x2c => ("aload_2", Operand::None);
        0x2d => ("aload_3", Operand::None);
        0x2e => ("iaload", Operand::None);
        0x2f => ("laload", Operand::None);
        0x30 => ("faload", Operand::None);
        0x31 => ("daload", Operand::None);
        0x32 => ("aaload", Operand::None);
        0x33 => ("baload", Operand::None);
        0x34 => ("caload", Operand::None);
        0x35 => ("saload", Operand::None);
        0x36 => ("istore", Operand::Local);
        0x37 => ("lstore", Operand::Local);
        0x38 => ("fstore", Operand::Local);
        0x39 => ("dstore", Operand::Local);
        0x3a => ("astore", Operand::Local);
        0x3b => ("istore_0", Operand::None);
        0x3c => ("istore_1", Operand::None);
        0x3d => ("istore_2", Operand::None);
        0x3e => ("istore_3", Operand::None);
        0x3f => ("lstore_0", Operand::None);
        0x40 => ("lstore_1", Operand::None);
        0x41 => ("lstore_2", Operand::None);
        0x42 => ("lstore_3", Operand::None);
        0x43 => ("fstore_0", Operand::None);
        0x44 => ("fstore_1", Operand::None);
        0x45 => ("fstore_2", Operand::None);
        0x46 => ("fstore_3", Operand::None);
        0x47 => ("dstore_0", Operand::None);
        0x48 => ("dstore_1", Operand::None);
        0x49 => ("dstore_2", Operand::None);
        0x4a => ("dstore_3", Operand::None);
        0x4b => ("astore_0", Operand::None);
        0x4c => ("astore_1", Operand::None);
        0x4d => ("astore_2", Operand::None);
        0x4e => ("astore_3", Operand::None);
        0x4f => ("iastore", Operand::None);
        0x50 => ("lastore", Operand::None);
        0x51 => ("fastore", Operand::None);
        0x52 => ("dastore", Operand::None);
        0x53 => ("aastore", Operand::None);
        0x54 => ("bastore", Operand::None);
        0x55 => ("castore", Operand::None);
        0x56 => ("sastore", Operand::None);
        0x57 => ("pop", Operand::None);
        0x58 => ("pop2", Operand::None);
        0x59 => ("dup", Operand::None);
        0x5a => ("dup_x1", Operand::None);
        0x5b => ("dup_x2", Operand::None);
        0x5c => ("dup2", Operand::None);
        0x5d => ("dup2_x1", Operand::None);
        0x5e => ("dup2_x2", Operand::None);
        0x5f => ("swap", Operand::None);
        0x60 => ("iadd", Operand::None);
        0x61 => ("ladd", Operand::None);
        0x62 => ("fadd", Operand::None);
        0x63 => ("dadd", Operand::None);
        0x64 => ("isub", Operand::None);
        0x65 => ("lsub", Operand::None);
        0x66 => ("fsub", Operand::None);
        0x67 => ("dsub", Operand::None);
        0x68 => ("imul", Operand::None);
        0x69 => ("lmul", Operand::None);
        0x6a => ("fmul", Operand::None);
        0x6b => ("dmul", Operand::None);
        0x6c => ("idiv", Operand::None);
        0x6d => ("ldiv", Operand::None);
        0x6e => ("fdiv", Operand::None);
        0x6f => ("ddiv", Operand::None);
        0x70 => ("irem", Operand::None);
        0x71 => ("lrem", Operand::None);
        0x72 => ("frem", Operand::None);
        0x73 => ("drem", Operand::None);
        0x74 => ("ineg", Operand::None);
        0x75 => ("lneg", Operand::None);
        0x76 => ("fneg", Operand::None);
        0x77 => ("dneg", Operand::None);
        0x78 => ("ishl", Operand::None);
        0x79 => ("lshl", Operand::None);
        0x7a => ("ishr", Operand::None);
        0x7b => ("lshr", Operand::None);
        0x7c => ("iushr", Operand::None);
        0x7d => ("lushr", Operand::None);
        0x7e => ("iand", Operand::None);
        0x7f => ("land", Operand::None);
        0x80 => ("ior", Operand::None);
        0x81 => ("lor", Operand::None);
        0x82 => ("ixor", Operand::None);
        0x83 => ("lxor", Operand::None);
        0x84 => ("iinc", Operand::Iinc);
        0x85 => ("i2l", Operand::None);
        0x86 => ("i2f", Operand::None);
        0x87 => ("i2d", Operand::None);
        0x88 => ("l2i", Operand::None);
        0x89 => ("l2f", Operand::None);
        0x8a => ("l2d", Operand::None);
        0x8b => ("f2i", Operand::None);
        0x8c => ("f2l", Operand::None);
        0x8d => ("f2d", Operand::None);
        0x8e => ("d2i", Operand::None);
        0x8f => ("d2l", Operand::None);
        0x90 => ("d2f", Operand::None);
        0x91 => ("i2b", Operand::None);
        0x92 => ("i2c", Operand::None);
        0x93 => ("i2s", Operand::None);
        0x94 => ("lcmp", Operand::None);
        0x95 => ("fcmpl", Operand::None);
        0x96 => ("fcmpg", Operand::None);
        0x97 => ("dcmpl", Operand::None);
        0x98 => ("dcmpg", Operand::None);
        0x99 => ("ifeq", Operand::Branch);
        0x9a => ("ifne", Operand::Branch);
        0x9b => ("iflt", Operand::Branch);
        0x9c => ("ifge", Operand::Branch);
        0x9d => ("ifgt", Operand::Branch);
        0x9e => ("ifle", Operand::Branch);
        0x9f => ("if_icmpeq", Operand::Branch);
        0xa0 => ("if_icmpne", Operand::Branch);
        0xa1 => ("if_icmplt", Operand::Branch);
        0xa2 => ("if_icmpge", Operand::Branch);
        0xa3 => ("if_icmpgt", Operand::Branch);
        0xa4 => ("if_icmple", Operand::Branch);
        0xa5 => ("if_acmpeq", Operand::Branch);
        0xa6 => ("if_acmpne", Operand::Branch);
        0xa7 => ("goto", Operand::Branch);
        0xa8 => ("jsr", Operand::Branch);
        0xa9 => ("ret", Operand::Local);
        0xaa => ("tableswitch", Operand::TableSwitch);
        0xab => ("lookupswitch", Operand::LookupSwitch);
        0xac => ("ireturn", Operand::None);
        0xad => ("lreturn", Operand::None);
        0xae => ("freturn", Operand::None);
        0xaf => ("dreturn", Operand::None);
        0xb0 => ("areturn", Operand::None);
        0xb1 => ("return", Operand::None);
        0xb2 => ("getstatic", Operand::Cp);
        0xb3 => ("putstatic", Operand::Cp);
        0xb4 => ("getfield", Operand::Cp);
        0xb5 => ("putfield", Operand::Cp);
        0xb6 => ("invokevirtual", Operand::Cp);
        0xb7 => ("invokespecial", Operand::Cp);
        0xb8 => ("invokestatic", Operand::Cp);
        0xb9 => ("invokeinterface", Operand::Interface);
        0xba => ("invokedynamic", Operand::InvokeDynamic);
        0xbb => ("new", Operand::Cp);
        0xbc => ("newarray", Operand::ArrayType);
        0xbd => ("anewarray", Operand::Cp);
        0xbe => ("arraylength", Operand::None);
        0xbf => ("athrow", Operand::None);
        0xc0 => ("checkcast", Operand::Cp);
        0xc1 => ("instanceof", Operand::Cp);
        0xc2 => ("monitorenter", Operand::None);
        0xc3 => ("monitorexit", Operand::None);
        0xc4 => ("wide", Operand::Wide);
        0xc5 => ("multianewarray", Operand::MultiANewArray);
        0xc6 => ("ifnull", Operand::Branch);
        0xc7 => ("ifnonnull", Operand::Branch);
        0xc8 => ("goto_w", Operand::BranchWide);
        0xc9 => ("jsr_w", Operand::BranchWide);
    }

    table
}

/// The primitive array types of `newarray`.
fn array_type_name(code: u8) -> &'static str {
    match code {
        4 => "boolean",
        5 => "char",
        6 => "float",
        7 => "double",
        8 => "byte",
        9 => "short",
        10 => "int",
        11 => "long",
        _ => "unknown",
    }
}

/// Renders a constant pool entry for the listing.
pub fn constant_text(pool: &ConstantPool, index: u16) -> String {
    match pool.get(index) {
        Some(Constant::Utf8(s)) => format!("\"{s}\""),
        Some(Constant::Integer(i)) => i.to_string(),
        Some(Constant::Float(f)) => format!("{f}f"),
        Some(Constant::Long(l)) => format!("{l}L"),
        Some(Constant::Double(d)) => format!("{d}d"),
        Some(Constant::String(i)) => {
            // `Constant::String` already holds the index of the `Utf8` entry.
            format!("String \"{}\"", pool.utf8(*i).unwrap_or_default())
        }
        Some(Constant::Class(i)) => pool.utf8(*i).unwrap_or_default().to_string(),
        Some(Constant::MethodType(i)) => {
            format!("MethodType {}", pool.utf8(*i).unwrap_or_default())
        }
        Some(Constant::Module(i)) => format!("Module {}", pool.utf8(*i).unwrap_or_default()),
        Some(Constant::Package(i)) => format!("Package {}", pool.utf8(*i).unwrap_or_default()),
        Some(Constant::MethodHandle(kind, ref_index)) => {
            let target = match pool.get(*ref_index) {
                Some(Constant::Fieldref(..)) | Some(Constant::Methodref(..)) => {
                    pool.member_ref(*ref_index)
                        .map(|(owner, name, desc)| format!("{owner}.{name}:{desc}"))
                        .unwrap_or_default()
                }
                _ => pool
                    .utf8(*ref_index)
                    .map(|s| s.to_string())
                    .unwrap_or_default(),
            };
            format!("MethodHandle kind={kind} {target}")
        }
        Some(Constant::InvokeDynamic(bootstrap, nat)) => {
            let (name, descriptor) = pool
                .name_and_type(*nat)
                .unwrap_or(("", ""));
            format!("InvokeDynamic #{bootstrap} {name}:{descriptor}")
        }
        Some(Constant::Dynamic(bootstrap, nat)) => {
            let (name, descriptor) = pool
                .name_and_type(*nat)
                .unwrap_or(("", ""));
            format!("Dynamic #{bootstrap} {name}:{descriptor}")
        }
        Some(Constant::NameAndType(n, d)) => format!(
            "{name}:{descriptor}",
            name = pool.utf8(*n).unwrap_or_default(),
            descriptor = pool.utf8(*d).unwrap_or_default()
        ),
        Some(Constant::Fieldref(..))
        | Some(Constant::Methodref(..))
        | Some(Constant::InterfaceMethodref(..)) => match pool.member_ref(index) {
            Some((owner, name, descriptor)) => format!("{owner}.{name}:{descriptor}"),
            None => format!("#{index}"),
        },
        Some(Constant::Placeholder) | None => format!("#{index}"),
    }
}

/// The local variable slot, with its name when the table knows it.
fn local_text(slot: u16, names: &HashMap<u16, String>) -> String {
    match names.get(&slot) {
        Some(name) if !name.is_empty() => format!("{slot} // {name}"),
        _ => slot.to_string(),
    }
}

/// Disassembles the code of a method.
pub fn disassemble(code: &Code, pool: &ConstantPool) -> Vec<Instruction> {
    let names = crate::classfile::local_names(code);
    let bytes = &code.bytes;
    let mut out = Vec::new();
    let mut pos = 0usize;

    while pos < bytes.len() {
        let offset = pos as u16;
        let op = bytes[pos];
        pos += 1;

        let line = code
            .line_numbers
            .iter()
            .filter(|l| l.start_pc <= offset)
            .max_by_key(|l| l.start_pc)
            .map(|l| l.line);

        let (mnemonic, kind) = match OPCODES[op as usize] {
            (Some(name), kind) => (name, kind),
            (None, _) => ("unknown", Operand::None),
        };

        let mut operands = String::new();
        match kind {
            Operand::None => {}
            Operand::Byte => {
                let v = *bytes.get(pos).unwrap_or(&0) as i8;
                pos += 1;
                operands = v.to_string();
            }
            Operand::Short => {
                let v = read_u16(bytes, pos) as i16;
                pos += 2;
                operands = v.to_string();
            }
            Operand::Cp1 => {
                let idx = *bytes.get(pos).unwrap_or(&0) as u16;
                pos += 1;
                operands = constant_text(pool, idx);
            }
            Operand::Cp => {
                let idx = read_u16(bytes, pos);
                pos += 2;
                operands = constant_text(pool, idx);
            }
            Operand::Local => {
                let slot = *bytes.get(pos).unwrap_or(&0) as u16;
                pos += 1;
                operands = local_text(slot, &names);
            }
            Operand::LocalWide => {
                let slot = read_u16(bytes, pos);
                pos += 2;
                operands = local_text(slot, &names);
            }
            Operand::Branch => {
                let rel = read_u16(bytes, pos) as i16;
                pos += 2;
                let target = offset as i32 + rel as i32;
                operands = format!("{target}");
            }
            Operand::BranchWide => {
                let rel = read_u32(bytes, pos) as i32;
                pos += 4;
                let target = offset as i32 + rel;
                operands = format!("{target}");
            }
            Operand::Iinc => {
                let slot = *bytes.get(pos).unwrap_or(&0) as u16;
                let value = *bytes.get(pos + 1).unwrap_or(&0) as i8;
                pos += 2;
                operands = format!("{} {}", local_text(slot, &names), value);
            }
            Operand::ArrayType => {
                let code = *bytes.get(pos).unwrap_or(&0);
                pos += 1;
                operands = array_type_name(code).to_string();
            }
            Operand::Interface => {
                let idx = read_u16(bytes, pos);
                let count = *bytes.get(pos + 2).unwrap_or(&0);
                pos += 3;
                operands = format!("{}, {}", constant_text(pool, idx), count);
            }
            Operand::InvokeDynamic => {
                let idx = read_u16(bytes, pos);
                pos += 4;
                operands = constant_text(pool, idx);
            }
            Operand::MultiANewArray => {
                let idx = read_u16(bytes, pos);
                let dims = *bytes.get(pos + 2).unwrap_or(&0);
                pos += 3;
                operands = format!("{}, {}", constant_text(pool, idx), dims);
            }
            Operand::TableSwitch => {
                let mut base = pos;
                // The padding aligns the default value on a four byte boundary
                // counted from the start of the code array.
                while base % 4 != 0 {
                    base += 1;
                }
                let default = read_i32(bytes, base) + offset as i32;
                let low = read_i32(bytes, base + 4);
                let high = read_i32(bytes, base + 8);
                let count = (high - low + 1).max(0) as usize;
                let mut targets = Vec::with_capacity(count);
                for i in 0..count {
                    let rel = read_i32(bytes, base + 12 + i * 4);
                    targets.push((offset as i32 + rel).to_string());
                }
                pos = base + 12 + count * 4;
                operands = format!(
                    "{default} ({low}..{high}) : {}",
                    targets.join(", ")
                );
            }
            Operand::LookupSwitch => {
                let mut base = pos;
                while base % 4 != 0 {
                    base += 1;
                }
                let default = read_i32(bytes, base) + offset as i32;
                let pairs = read_i32(bytes, base + 4).max(0) as usize;
                let mut targets = Vec::with_capacity(pairs);
                for i in 0..pairs {
                    let key = read_i32(bytes, base + 8 + i * 8);
                    let rel = read_i32(bytes, base + 12 + i * 8);
                    targets.push(format!("{key}:{}", offset as i32 + rel));
                }
                pos = base + 8 + pairs * 8;
                operands = format!("{default} : {}", targets.join(", "));
            }
            Operand::Wide => {
                let inner = *bytes.get(pos).unwrap_or(&0);
                pos += 1;
                let (inner_name, inner_kind) = OPCODES[inner as usize];
                let inner_name = inner_name.unwrap_or("unknown");
                match inner_kind {
                    Operand::Iinc => {
                        let slot = read_u16(bytes, pos);
                        let value = read_u16(bytes, pos + 2) as i16;
                        pos += 4;
                        operands = format!("{inner_name} {} {}", local_text(slot, &names), value);
                    }
                    _ => {
                        let slot = read_u16(bytes, pos);
                        pos += 2;
                        operands = format!("{inner_name} {}", local_text(slot, &names));
                    }
                }
            }
        }

        out.push(Instruction {
            offset,
            mnemonic,
            operands,
            line,
        });
    }

    out
}

fn read_u16(data: &[u8], offset: usize) -> u16 {
    let Some(bytes) = data.get(offset..offset + 2) else {
        return 0;
    };
    u16::from_be_bytes([bytes[0], bytes[1]])
}

fn read_u32(data: &[u8], offset: usize) -> u32 {
    let Some(bytes) = data.get(offset..offset + 4) else {
        return 0;
    };
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn read_i32(data: &[u8], offset: usize) -> i32 {
    let Some(bytes) = data.get(offset..offset + 4) else {
        return 0;
    };
    i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}
