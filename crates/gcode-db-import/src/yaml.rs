//! A small owned YAML tree, decoupled from the YAML library's API.

use saphyr::{LoadableYamlNode, ScalarOwned, YamlOwned};

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Seq(Vec<Node>),
    Map(Vec<(String, Node)>),
}

impl Node {
    pub fn parse(text: &str) -> Result<Node, String> {
        let docs = YamlOwned::load_from_str(text).map_err(|e| e.to_string())?;
        Ok(docs.into_iter().next().map(convert).unwrap_or(Node::Null))
    }

    pub fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Node::Map(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Scalar as text (numbers and booleans included).
    pub fn scalar_text(&self) -> Option<String> {
        match self {
            Node::Str(s) => Some(s.clone()),
            Node::Int(i) => Some(i.to_string()),
            Node::Float(f) => Some(f.to_string()),
            Node::Bool(b) => Some(b.to_string()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Node::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_seq(&self) -> &[Node] {
        match self {
            Node::Seq(items) => items,
            _ => &[],
        }
    }

    /// A string or a list of strings, as a list.
    pub fn string_list(&self) -> Vec<String> {
        match self {
            Node::Seq(items) => items.iter().filter_map(Node::scalar_text).collect(),
            other => other.scalar_text().into_iter().collect(),
        }
    }
}

fn convert(node: YamlOwned) -> Node {
    match node {
        YamlOwned::Value(scalar) => match scalar {
            ScalarOwned::Null => Node::Null,
            ScalarOwned::Boolean(b) => Node::Bool(b),
            ScalarOwned::Integer(i) => Node::Int(i),
            ScalarOwned::FloatingPoint(f) => Node::Float(f.into_inner()),
            ScalarOwned::String(s) => Node::Str(s),
        },
        YamlOwned::Representation(s, _, _) => Node::Str(s),
        YamlOwned::Sequence(items) => Node::Seq(items.into_iter().map(convert).collect()),
        YamlOwned::Mapping(map) => Node::Map(
            map.into_iter()
                .map(|(k, v)| (convert(k).scalar_text().unwrap_or_default(), convert(v)))
                .collect(),
        ),
        YamlOwned::Tagged(_, inner) => convert(*inner),
        _ => Node::Null,
    }
}
