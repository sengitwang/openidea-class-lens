//! Java `.class` file parser (JVM Specification, chapter 4).
//!
//! Reads the whole class file into plain Rust structures: the constant pool,
//! the class header, fields, methods and the attributes that matter for
//! decompiling (code, annotations, signatures, inner classes, bootstrap
//! methods). Everything else is kept as raw bytes so unknown attributes never
//! break the parse.

use std::collections::HashMap;

pub const MAGIC: u32 = 0xCAFE_BABE;

// ---------------------------------------------------------------------------
// Constant pool
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum Constant {
    Utf8(String),
    Integer(i32),
    Float(f32),
    Long(i64),
    Double(f64),
    /// Name of a class or interface, in internal form (`java/lang/String`).
    Class(u16),
    /// String literal, an index into `Utf8`.
    String(u16),
    Fieldref(u16, u16),
    Methodref(u16, u16),
    InterfaceMethodref(u16, u16),
    NameAndType(u16, u16),
    MethodHandle(u8, u16),
    MethodType(u16),
    Dynamic(u16, u16),
    InvokeDynamic(u16, u16),
    Module(u16),
    Package(u16),
    /// The second slot of a `long` or a `double`.
    Placeholder,
}

#[derive(Debug, Clone, Default)]
pub struct ConstantPool {
    entries: Vec<Constant>,
}

impl ConstantPool {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, index: u16) -> Option<&Constant> {
        self.entries.get(index as usize)
    }

    pub fn utf8(&self, index: u16) -> Option<&str> {
        match self.get(index) {
            Some(Constant::Utf8(s)) => Some(s),
            _ => None,
        }
    }

    /// The internal name of a class, `java/lang/String`.
    pub fn class_name(&self, index: u16) -> Option<&str> {
        match self.get(index) {
            Some(Constant::Class(name)) => self.utf8(*name),
            _ => None,
        }
    }

    /// A string literal.
    pub fn string_value(&self, index: u16) -> Option<&str> {
        match self.get(index) {
            Some(Constant::String(utf8)) => self.utf8(*utf8),
            _ => None,
        }
    }

    /// The (name, descriptor) of a `NameAndType`.
    pub fn name_and_type(&self, index: u16) -> Option<(&str, &str)> {
        match self.get(index) {
            Some(Constant::NameAndType(name, descriptor)) => {
                Some((self.utf8(*name)?, self.utf8(*descriptor)?))
            }
            _ => None,
        }
    }

    /// The class, name and descriptor behind a field or method reference.
    pub fn member_ref(&self, index: u16) -> Option<(String, String, String)> {
        let (class, nat) = match self.get(index) {
            Some(Constant::Fieldref(c, n))
            | Some(Constant::Methodref(c, n))
            | Some(Constant::InterfaceMethodref(c, n)) => (*c, *n),
            _ => return None,
        };
        let owner = self.class_name(class)?.to_string();
        let (name, descriptor) = self.name_and_type(nat)?;
        Some((owner, name.to_string(), descriptor.to_string()))
    }

    /// Every `Utf8` constant, for string scans.
    pub fn utf8_constants(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().filter_map(|c| match c {
            Constant::Utf8(s) => Some(s.as_str()),
            _ => None,
        })
    }
}

// ---------------------------------------------------------------------------
// Attributes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Attribute {
    pub name: String,
    pub data: Vec<u8>,
}

impl Attribute {
    pub fn is(&self, name: &str) -> bool {
        self.name == name
    }
}

#[derive(Debug, Clone, Default)]
pub struct Code {
    pub max_stack: u16,
    pub max_locals: u16,
    pub bytes: Vec<u8>,
    pub exceptions: Vec<ExceptionHandler>,
    pub line_numbers: Vec<LineNumber>,
    pub local_variables: Vec<LocalVariable>,
}

#[derive(Debug, Clone, Copy)]
pub struct ExceptionHandler {
    pub start_pc: u16,
    pub end_pc: u16,
    pub handler_pc: u16,
    /// Index into the constant pool, or `None` for `finally` blocks.
    pub catch_type: Option<u16>,
}

#[derive(Debug, Clone, Copy)]
pub struct LineNumber {
    pub start_pc: u16,
    pub line: u16,
}

#[derive(Debug, Clone)]
pub struct LocalVariable {
    pub start_pc: u16,
    pub length: u16,
    pub name: String,
    pub descriptor: String,
    pub index: u16,
}

#[derive(Debug, Clone, Default)]
pub struct Member {
    pub access_flags: u16,
    pub name: String,
    pub descriptor: String,
    pub attributes: Vec<Attribute>,
}

impl Member {
    /// The `Code` attribute of a method.
    pub fn code(&self, pool: &ConstantPool) -> Option<Code> {
        self.attributes
            .iter()
            .find(|a| a.is("Code"))
            .and_then(|a| parse_code(&a.data, pool).ok())
    }

    /// The annotations of the member.
    pub fn annotations(&self, pool: &ConstantPool) -> Vec<Annotation> {
        let mut out = Vec::new();
        for attr in &self.attributes {
            if attr.is("RuntimeVisibleAnnotations") || attr.is("RuntimeInvisibleAnnotations") {
                if let Ok(list) = parse_annotations(&attr.data, pool) {
                    out.extend(list);
                }
            }
        }
        out
    }

    /// The generic signature of the member, when it has one.
    pub fn signature<'a>(&self, pool: &'a ConstantPool) -> Option<&'a str> {
        let attr = self.attributes.iter().find(|a| a.is("Signature"))?;
        let idx = read_u16(&attr.data, 0)?;
        pool.utf8(idx)
    }

    /// The compile-time constant value of a field.
    pub fn constant_value(&self, pool: &ConstantPool) -> Option<Constant> {
        let attr = self.attributes.iter().find(|a| a.is("ConstantValue"))?;
        let idx = read_u16(&attr.data, 0)?;
        pool.get(idx).cloned()
    }

    /// The `Exceptions` attribute: the declared checked exceptions.
    pub fn thrown_exceptions(&self, pool: &ConstantPool) -> Vec<String> {
        let Some(attr) = self.attributes.iter().find(|a| a.is("Exceptions")) else {
            return Vec::new();
        };
        let Some(count) = read_u16(&attr.data, 0) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for i in 0..count as usize {
            // The table starts with its own count, so the indexes begin at 2.
            let Some(idx) = read_u16(&attr.data, 2 + i * 2) else {
                break;
            };
            if let Some(name) = pool.class_name(idx) {
                out.push(name.replace('/', "."));
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Class file
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct ClassFile {
    pub minor: u16,
    pub major: u16,
    pub pool: ConstantPool,
    pub access_flags: u16,
    pub this_class: u16,
    pub super_class: u16,
    pub interfaces: Vec<u16>,
    pub fields: Vec<Member>,
    pub methods: Vec<Member>,
    pub attributes: Vec<Attribute>,
}

impl ClassFile {
    /// The binary name of the class, `com.example.Foo`.
    pub fn class_name(&self) -> String {
        let internal = self.pool.class_name(self.this_class).unwrap_or("<unknown>");
        internal.replace('/', ".")
    }

    /// The superclass binary name, if any.
    pub fn super_name(&self) -> Option<String> {
        if self.super_class == 0 {
            return None;
        }
        self.pool
            .class_name(self.super_class)
            .map(|s| s.replace('/', "."))
    }

    /// The interface binary names.
    pub fn interface_names(&self) -> Vec<String> {
        self.interfaces
            .iter()
            .filter_map(|i| self.pool.class_name(*i))
            .map(|s| s.replace('/', "."))
            .collect()
    }

    /// The `SourceFile` attribute, when the compiler kept it.
    pub fn source_file(&self) -> Option<String> {
        let attr = self.attributes.iter().find(|a| a.is("SourceFile"))?;
        let idx = read_u16(&attr.data, 0)?;
        self.pool.utf8(idx).map(|s| s.to_string())
    }

    /// The generic signature of the class, when it has one.
    pub fn signature(&self) -> Option<&str> {
        let attr = self.attributes.iter().find(|a| a.is("Signature"))?;
        let idx = read_u16(&attr.data, 0)?;
        self.pool.utf8(idx)
    }

    /// The `RuntimeVisibleAnnotations` / `RuntimeInvisibleAnnotations` of the class.
    pub fn annotations(&self) -> Vec<Annotation> {
        let mut out = Vec::new();
        for attr in &self.attributes {
            if attr.is("RuntimeVisibleAnnotations") || attr.is("RuntimeInvisibleAnnotations") {
                if let Ok(list) = parse_annotations(&attr.data, &self.pool) {
                    out.extend(list);
                }
            }
        }
        out
    }

    /// The inner classes declared by this class.
    pub fn inner_classes(&self) -> Vec<InnerClass> {
        let Some(attr) = self.attributes.iter().find(|a| a.is("InnerClasses")) else {
            return Vec::new();
        };
        let Some(count) = read_u16(&attr.data, 0) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for i in 0..count as usize {
            // The table starts with its own count, so the entries begin at 2.
            let base = 2 + i * 8;
            let Some(inner) = read_u16(&attr.data, base) else { break };
            let Some(outer) = read_u16(&attr.data, base + 2) else { break };
            let Some(name_idx) = read_u16(&attr.data, base + 4) else { break };
            let Some(flags) = read_u16(&attr.data, base + 6) else { break };
            out.push(InnerClass {
                inner: self.pool.class_name(inner).unwrap_or("").replace('/', "."),
                outer: if outer == 0 {
                    None
                } else {
                    self.pool.class_name(outer).map(|s| s.replace('/', "."))
                },
                name: if name_idx == 0 {
                    None
                } else {
                    self.pool.utf8(name_idx).map(|s| s.to_string())
                },
                access_flags: flags,
            });
        }
        out
    }

    /// The bootstrap methods, used by `invokedynamic`.
    pub fn bootstrap_methods(&self) -> Vec<BootstrapMethod> {
        let Some(attr) = self.attributes.iter().find(|a| a.is("BootstrapMethods")) else {
            return Vec::new();
        };
        let Some(count) = read_u16(&attr.data, 0) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut pos = 1usize;
        for _ in 0..count {
            let Some(ref_idx) = read_u16(&attr.data, pos) else { break };
            pos += 2;
            let Some(arg_count) = read_u16(&attr.data, pos) else { break };
            pos += 2;
            let mut args = Vec::new();
            for _ in 0..arg_count {
                let Some(arg) = read_u16(&attr.data, pos) else { break };
                pos += 2;
                args.push(arg);
            }
            out.push(BootstrapMethod {
                method_ref: ref_idx,
                arguments: args,
            });
        }
        out
    }

    /// Java version of the class file, `52.0` for Java 8.
    pub fn java_version(&self) -> String {
        format!("{}.{}", self.major, self.minor)
    }
}

#[derive(Debug, Clone)]
pub struct InnerClass {
    pub inner: String,
    pub outer: Option<String>,
    pub name: Option<String>,
    pub access_flags: u16,
}

#[derive(Debug, Clone)]
pub struct BootstrapMethod {
    pub method_ref: u16,
    pub arguments: Vec<u16>,
}

// ---------------------------------------------------------------------------
// Annotations
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Annotation {
    /// The annotation type, `org.junit.Test`.
    pub type_name: String,
    pub visible: bool,
    pub pairs: Vec<(String, ElementValue)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ElementValue {
    Const(Constant),
    Enum { type_name: String, const_name: String },
    Class(u16),
    Annotation(Annotation),
    Array(Vec<ElementValue>),
}

impl ElementValue {
    /// A readable form of the value, for the source view.
    pub fn display(&self, pool: &ConstantPool) -> String {
        match self {
            ElementValue::Const(Constant::Utf8(s)) => format!("\"{s}\""),
            ElementValue::Const(Constant::Integer(i)) => i.to_string(),
            ElementValue::Const(Constant::Long(l)) => format!("{l}L"),
            ElementValue::Const(Constant::Float(f)) => format!("{f}f"),
            ElementValue::Const(Constant::Double(d)) => format!("{d}d"),
            ElementValue::Const(Constant::String(i)) => {
                format!("\"{}\"", pool.string_value(*i).unwrap_or(""))
            }
            ElementValue::Const(Constant::Class(i)) => {
                format!("{}.class", pool.class_name(*i).unwrap_or("").replace('/', "."))
            }
            ElementValue::Const(other) => format!("{other:?}"),
            ElementValue::Enum { type_name, const_name } => {
                format!("{}.{}", type_name.replace('/', "."), const_name)
            }
            ElementValue::Class(i) => {
                format!("{}.class", descriptor_class_name(pool, *i).unwrap_or_default())
            }
            ElementValue::Annotation(a) => format!("@{}", a.type_name.replace('/', ".")),
            ElementValue::Array(items) => {
                let inner: Vec<String> = items.iter().map(|v| v.display(pool)).collect();
                format!("{{{}}}", inner.join(", "))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

/// A parse error with the offset where it happened.
#[derive(Debug, Clone)]
pub struct ParseError {
    pub offset: usize,
    pub message: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} at offset {}", self.message, self.offset)
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Reader { data, pos: 0 }
    }

    fn u1(&mut self) -> Result<u8, ParseError> {
        let v = *self
            .data
            .get(self.pos)
            .ok_or_else(|| self.err("unexpected end of file"))?;
        self.pos += 1;
        Ok(v)
    }

    fn u2(&mut self) -> Result<u16, ParseError> {
        let bytes = self
            .data
            .get(self.pos..self.pos + 2)
            .ok_or_else(|| self.err("unexpected end of file"))?;
        self.pos += 2;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn u4(&mut self) -> Result<u32, ParseError> {
        let bytes = self
            .data
            .get(self.pos..self.pos + 4)
            .ok_or_else(|| self.err("unexpected end of file"))?;
        self.pos += 4;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn u8(&mut self) -> Result<u64, ParseError> {
        let bytes = self
            .data
            .get(self.pos..self.pos + 8)
            .ok_or_else(|| self.err("unexpected end of file"))?;
        self.pos += 8;
        Ok(u64::from_be_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], ParseError> {
        let slice = self
            .data
            .get(self.pos..self.pos + len)
            .ok_or_else(|| self.err("unexpected end of file"))?;
        self.pos += len;
        Ok(slice)
    }

    fn err(&self, message: &str) -> ParseError {
        ParseError {
            offset: self.pos,
            message: message.to_string(),
        }
    }
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset + 2)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

/// Parses a class file.
pub fn parse(data: &[u8]) -> Result<ClassFile, ParseError> {
    let mut r = Reader::new(data);

    let magic = r.u4()?;
    if magic != MAGIC {
        return Err(ParseError {
            offset: 0,
            message: format!("not a class file (magic 0x{magic:08X})"),
        });
    }
    let minor = r.u2()?;
    let major = r.u2()?;

    let pool = parse_constant_pool(&mut r)?;

    let access_flags = r.u2()?;
    let this_class = r.u2()?;
    let super_class = r.u2()?;
    let interface_count = r.u2()?;
    let mut interfaces = Vec::with_capacity(interface_count as usize);
    for _ in 0..interface_count {
        interfaces.push(r.u2()?);
    }

    let fields = parse_members(&mut r, &pool)?;
    let methods = parse_members(&mut r, &pool)?;
    let attributes = parse_attributes(&mut r, &pool)?;

    Ok(ClassFile {
        minor,
        major,
        pool,
        access_flags,
        this_class,
        super_class,
        interfaces,
        fields,
        methods,
        attributes,
    })
}

fn parse_constant_pool(r: &mut Reader) -> Result<ConstantPool, ParseError> {
    let count = r.u2()?;
    let mut entries: Vec<Constant> = Vec::with_capacity(count as usize);
    // Index 0 is unused; `entries[0]` mirrors it.
    entries.push(Constant::Placeholder);

    let mut i = 1u16;
    while i < count {
        let tag = r.u1()?;
        let (constant, slots) = match tag {
            1 => {
                let len = r.u2()? as usize;
                let bytes = r.take(len)?;
                (Constant::Utf8(decode_modified_utf8(bytes)), 1)
            }
            3 => (Constant::Integer(r.u4()? as i32), 1),
            4 => (Constant::Float(f32::from_bits(r.u4()?)), 1),
            5 => (Constant::Long(r.u8()? as i64), 2),
            6 => (Constant::Double(f64::from_bits(r.u8()?)), 2),
            7 => (Constant::Class(r.u2()?), 1),
            8 => (Constant::String(r.u2()?), 1),
            9 => {
                let c = r.u2()?;
                let n = r.u2()?;
                (Constant::Fieldref(c, n), 1)
            }
            10 => {
                let c = r.u2()?;
                let n = r.u2()?;
                (Constant::Methodref(c, n), 1)
            }
            11 => {
                let c = r.u2()?;
                let n = r.u2()?;
                (Constant::InterfaceMethodref(c, n), 1)
            }
            12 => {
                let n = r.u2()?;
                let d = r.u2()?;
                (Constant::NameAndType(n, d), 1)
            }
            15 => {
                let k = r.u1()?;
                let r2 = r.u2()?;
                (Constant::MethodHandle(k, r2), 1)
            }
            16 => (Constant::MethodType(r.u2()?), 1),
            17 => {
                let b = r.u2()?;
                let n = r.u2()?;
                (Constant::Dynamic(b, n), 1)
            }
            18 => {
                let b = r.u2()?;
                let n = r.u2()?;
                (Constant::InvokeDynamic(b, n), 1)
            }
            19 => (Constant::Module(r.u2()?), 1),
            20 => (Constant::Package(r.u2()?), 1),
            other => {
                return Err(ParseError {
                    offset: r.pos - 1,
                    message: format!("unknown constant pool tag {other}"),
                })
            }
        };
        entries.push(constant);
        // A `long` or a `double` takes two slots in the pool.
        if slots == 2 {
            entries.push(Constant::Placeholder);
        }
        i += slots;
    }

    Ok(ConstantPool { entries })
}

fn parse_members(r: &mut Reader, pool: &ConstantPool) -> Result<Vec<Member>, ParseError> {
    let count = r.u2()?;
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let access_flags = r.u2()?;
        let name_index = r.u2()?;
        let descriptor_index = r.u2()?;
        let attributes = parse_attributes(r, pool)?;
        out.push(Member {
            access_flags,
            name: pool.utf8(name_index).unwrap_or("").to_string(),
            descriptor: pool.utf8(descriptor_index).unwrap_or("").to_string(),
            attributes,
        });
    }
    Ok(out)
}

fn parse_attributes(r: &mut Reader, pool: &ConstantPool) -> Result<Vec<Attribute>, ParseError> {
    let count = r.u2()?;
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let name_index = r.u2()?;
        let len = r.u4()? as usize;
        let data = r.take(len)?.to_vec();
        out.push(Attribute {
            name: pool.utf8(name_index).unwrap_or("").to_string(),
            data,
        });
    }
    Ok(out)
}

/// Parses a `Code` attribute.
pub fn parse_code(data: &[u8], pool: &ConstantPool) -> Result<Code, ParseError> {
    let mut r = Reader::new(data);
    let max_stack = r.u2()?;
    let max_locals = r.u2()?;
    let code_len = r.u4()? as usize;
    let bytes = r.take(code_len)?.to_vec();

    let exception_count = r.u2()?;
    let mut exceptions = Vec::with_capacity(exception_count as usize);
    for _ in 0..exception_count {
        exceptions.push(ExceptionHandler {
            start_pc: r.u2()?,
            end_pc: r.u2()?,
            handler_pc: r.u2()?,
            catch_type: match r.u2()? {
                0 => None,
                other => Some(other),
            },
        });
    }

    // The nested attributes carry the line numbers and the local names.
    let mut line_numbers = Vec::new();
    let mut local_variables = Vec::new();
    let nested_count = r.u2()?;
    for _ in 0..nested_count {
        let name_index = r.u2()?;
        let len = r.u4()? as usize;
        let nested = r.take(len)?;
        match pool.utf8(name_index) {
            Some("LineNumberTable") => {
                let mut nr = Reader::new(nested);
                let count = nr.u2().unwrap_or(0);
                for _ in 0..count {
                    let Some(start_pc) = nr.u2().ok() else { break };
                    let Some(line) = nr.u2().ok() else { break };
                    line_numbers.push(LineNumber { start_pc, line });
                }
            }
            Some("LocalVariableTable") => {
                let mut nr = Reader::new(nested);
                let count = nr.u2().unwrap_or(0);
                for _ in 0..count {
                    let Some(start_pc) = nr.u2().ok() else { break };
                    let Some(length) = nr.u2().ok() else { break };
                    let Some(name_index) = nr.u2().ok() else { break };
                    let Some(descriptor_index) = nr.u2().ok() else { break };
                    let Some(index) = nr.u2().ok() else { break };
                    local_variables.push(LocalVariable {
                        start_pc,
                        length,
                        name: pool.utf8(name_index).unwrap_or("").to_string(),
                        descriptor: pool.utf8(descriptor_index).unwrap_or("").to_string(),
                        index,
                    });
                }
            }
            _ => {}
        }
    }

    Ok(Code {
        max_stack,
        max_locals,
        bytes,
        exceptions,
        line_numbers,
        local_variables,
    })
}

/// Parses an annotation attribute into a list of annotations.
pub fn parse_annotations(data: &[u8], pool: &ConstantPool) -> Result<Vec<Annotation>, ParseError> {
    let mut r = Reader::new(data);
    let count = r.u2()?;
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        out.push(parse_annotation(&mut r, pool)?);
    }
    Ok(out)
}

fn parse_annotation(r: &mut Reader, pool: &ConstantPool) -> Result<Annotation, ParseError> {
    let type_index = r.u2()?;
    let pair_count = r.u2()?;
    let mut pairs = Vec::with_capacity(pair_count as usize);
    for _ in 0..pair_count {
        let name_index = r.u2()?;
        let value = parse_element_value(r, pool)?;
        pairs.push((pool.utf8(name_index).unwrap_or("").to_string(), value));
    }
    Ok(Annotation {
        type_name: descriptor_class_name(pool, type_index).unwrap_or_default(),
        visible: true,
        pairs,
    })
}

/// The class name of a type descriptor, `Lcom/example/Foo;` -> `com.example.Foo`.
pub fn descriptor_class_name(pool: &ConstantPool, index: u16) -> Option<String> {
    let descriptor = pool.utf8(index)?;
    let trimmed = descriptor
        .strip_prefix('L')
        .and_then(|d| d.strip_suffix(';'))
        .unwrap_or(descriptor);
    Some(trimmed.replace('/', "."))
}

fn parse_element_value(r: &mut Reader, pool: &ConstantPool) -> Result<ElementValue, ParseError> {
    let tag = r.u1()? as char;
    match tag {
        'B' | 'C' | 'D' | 'F' | 'I' | 'J' | 'S' | 'Z' | 's' => {
            let idx = r.u2()?;
            let value = pool.get(idx).cloned().unwrap_or(Constant::Placeholder);
            Ok(ElementValue::Const(value))
        }
        'e' => {
            let type_index = r.u2()?;
            let name_index = r.u2()?;
            Ok(ElementValue::Enum {
                type_name: descriptor_class_name(pool, type_index).unwrap_or_default(),
                const_name: pool.utf8(name_index).unwrap_or("").to_string(),
            })
        }
        'c' => {
            let idx = r.u2()?;
            Ok(ElementValue::Class(idx))
        }
        '@' => {
            let annotation = parse_annotation(r, pool)?;
            Ok(ElementValue::Annotation(annotation))
        }
        '[' => {
            let count = r.u2()?;
            let mut items = Vec::with_capacity(count as usize);
            for _ in 0..count {
                items.push(parse_element_value(r, pool)?);
            }
            Ok(ElementValue::Array(items))
        }
        other => Err(ParseError {
            offset: r.pos - 1,
            message: format!("unknown annotation element tag '{other}'"),
        }),
    }
}

/// Decodes the JVM's modified UTF-8: `NUL` is stored as `C0 80`, everything
/// else is standard UTF-8.
pub fn decode_modified_utf8(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == 0xC0 && i + 1 < bytes.len() && bytes[i + 1] == 0x80 {
            out.push('\0');
            i += 2;
        } else if b < 0x80 {
            out.push(b as char);
            i += 1;
        } else if b & 0xE0 == 0xC0 && i + 1 < bytes.len() {
            let cp = (((b & 0x1F) as u32) << 6) | (bytes[i + 1] & 0x3F) as u32;
            out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
            i += 2;
        } else if b & 0xF0 == 0xE0 && i + 2 < bytes.len() {
            let cp = (((b & 0x0F) as u32) << 12)
                | (((bytes[i + 1] & 0x3F) as u32) << 6)
                | (bytes[i + 2] & 0x3F) as u32;
            out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
            i += 3;
        } else {
            out.push('\u{fffd}');
            i += 1;
        }
    }
    out
}

/// The access flags of a class, as words.
pub fn class_modifiers(flags: u16) -> Vec<&'static str> {
    let mut out = Vec::new();
    if flags & 0x0001 != 0 {
        out.push("public");
    }
    if flags & 0x0010 != 0 {
        out.push("final");
    }
    if flags & 0x0200 != 0 {
        out.push("interface");
    }
    if flags & 0x0400 != 0 {
        out.push("abstract");
    }
    if flags & 0x1000 != 0 {
        out.push("synthetic");
    }
    if flags & 0x2000 != 0 {
        out.push("annotation");
    }
    if flags & 0x4000 != 0 {
        out.push("enum");
    }
    if flags & 0x8000 != 0 {
        out.push("module");
    }
    out
}

/// The access flags of a field, as words.
///
/// The same bits mean different things for a field and for a method, so the
/// two have their own tables.
pub fn field_modifiers(flags: u16) -> Vec<&'static str> {
    let mut out = Vec::new();
    if flags & 0x0001 != 0 {
        out.push("public");
    }
    if flags & 0x0002 != 0 {
        out.push("private");
    }
    if flags & 0x0004 != 0 {
        out.push("protected");
    }
    if flags & 0x0008 != 0 {
        out.push("static");
    }
    if flags & 0x0010 != 0 {
        out.push("final");
    }
    if flags & 0x0040 != 0 {
        out.push("volatile");
    }
    if flags & 0x0080 != 0 {
        out.push("transient");
    }
    if flags & 0x1000 != 0 {
        out.push("synthetic");
    }
    if flags & 0x4000 != 0 {
        out.push("enum");
    }
    out
}

/// The access flags of a method, as words.
pub fn method_modifiers(flags: u16) -> Vec<&'static str> {
    let mut out = Vec::new();
    if flags & 0x0001 != 0 {
        out.push("public");
    }
    if flags & 0x0002 != 0 {
        out.push("private");
    }
    if flags & 0x0004 != 0 {
        out.push("protected");
    }
    if flags & 0x0008 != 0 {
        out.push("static");
    }
    if flags & 0x0010 != 0 {
        out.push("final");
    }
    if flags & 0x0020 != 0 {
        out.push("synchronized");
    }
    if flags & 0x0040 != 0 {
        out.push("bridge");
    }
    if flags & 0x0080 != 0 {
        out.push("varargs");
    }
    if flags & 0x0100 != 0 {
        out.push("native");
    }
    if flags & 0x0400 != 0 {
        out.push("abstract");
    }
    if flags & 0x0800 != 0 {
        out.push("strictfp");
    }
    if flags & 0x1000 != 0 {
        out.push("synthetic");
    }
    out
}

/// The JVM's type descriptors, as Java source types.
pub fn descriptor_to_source(descriptor: &str) -> String {
    match parse_type(descriptor) {
        Some((ty, rest)) if rest.is_empty() => ty,
        _ => descriptor.to_string(),
    }
}

/// The JVM's type descriptors, as Java source types.
pub fn parse_type(descriptor: &str) -> Option<(String, &str)> {
    let bytes = descriptor.as_bytes();
    let mut pos = 0;
    let ty = parse_type_at(bytes, &mut pos)?;
    Some((ty, &descriptor[pos..]))
}

fn parse_type_at(bytes: &[u8], pos: &mut usize) -> Option<String> {
    let b = *bytes.get(*pos)?;
    *pos += 1;
    Some(match b {
        b'B' => "byte".into(),
        b'C' => "char".into(),
        b'D' => "double".into(),
        b'F' => "float".into(),
        b'I' => "int".into(),
        b'J' => "long".into(),
        b'S' => "short".into(),
        b'Z' => "boolean".into(),
        b'V' => "void".into(),
        b'L' => {
            let end = bytes[*pos..].iter().position(|c| *c == b';')? + *pos;
            let name = String::from_utf8_lossy(&bytes[*pos..end]).replace('/', ".");
            *pos = end + 1;
            name
        }
        b'[' => {
            let mut dims = 0;
            while *pos < bytes.len() && bytes[*pos] == b'[' {
                dims += 1;
                *pos += 1;
            }
            let inner = parse_type_at(bytes, pos)?;
            format!("{inner}{}", "[]".repeat(dims))
        }
        _ => return None,
    })
}

/// Splits a method descriptor into its parameter types and its return type.
pub fn parse_method_descriptor(descriptor: &str) -> (Vec<String>, String) {
    let bytes = descriptor.as_bytes();
    if bytes.first() != Some(&b'(') {
        return (Vec::new(), descriptor.to_string());
    }
    let mut pos = 1usize;
    let mut params = Vec::new();
    while pos < bytes.len() && bytes[pos] != b')' {
        match parse_type_at(bytes, &mut pos) {
            Some(t) => params.push(t),
            None => break,
        }
    }
    if pos < bytes.len() {
        pos += 1; // ')'
    }
    let ret = parse_type_at(bytes, &mut pos).unwrap_or_else(|| "void".to_string());
    (params, ret)
}

/// The names of the local variables of a method, by slot.
pub fn local_names(code: &Code) -> HashMap<u16, String> {
    let mut out = HashMap::new();
    for var in &code.local_variables {
        out.entry(var.index)
            .or_insert_with(|| var.name.clone());
    }
    out
}
