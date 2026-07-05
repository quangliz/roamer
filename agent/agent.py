import sys
import os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import argparse
import json
import subprocess
from typing import Annotated, TypedDict
from openai import OpenAI

from langgraph.errors import GraphRecursionError
from langgraph.graph import StateGraph, END
from langgraph.graph.message import add_messages
from langchain_openai import ChatOpenAI
from langchain_core.messages import ToolMessage, SystemMessage, AIMessage, HumanMessage

from config import load_config, get_api_key, SOCKET_PATH
from tools import ALL_TOOLS, capture_and_analyze_screen
from memory import init_db, add_memory, query_memory
import socket

# Send state signals to C roamer Unix socket
def send_roamer_state(state: str):
    try:
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.connect(SOCKET_PATH)
        s.sendall(f"STATE {state}\n".encode("utf-8"))
        s.close()
    except Exception:
        pass

def send_roamer_text(text: str):
    try:
        hex_text = text.encode("utf-8").hex()
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.connect(SOCKET_PATH)
        s.sendall(f"TEXT {hex_text}\n".encode("utf-8"))
        s.close()
    except Exception:
        pass

HISTORY_PATH = os.path.expanduser("~/.roamer/history.json")

def load_history() -> list:
    if os.path.exists(HISTORY_PATH):
        try:
            with open(HISTORY_PATH, "r") as f:
                data = json.load(f)
                messages = []
                for msg in data:
                    role = msg.get("role")
                    content = msg.get("content")
                    if role == "human":
                        text = content_to_text(content).strip()
                        if text:
                            messages.append(HumanMessage(content=text))
                    elif role == "ai":
                        text = content_to_text(content).strip()
                        if text and not msg.get("tool_calls"):
                            messages.append(AIMessage(content=text))
                return messages[-16:]
        except Exception:
            pass
    return []

def save_history(messages: list):
    # Persist only user/assistant text. Tool-call protocol messages are valid
    # only inside one model turn and become invalid if replayed after truncation.
    data = []
    for msg in messages:
        if isinstance(msg, HumanMessage):
            text = content_to_text(msg.content).strip()
            if text:
                data.append({"role": "human", "content": text})
        elif isinstance(msg, AIMessage):
            text = content_to_text(msg.content).strip()
            if text and not getattr(msg, "tool_calls", None):
                data.append({"role": "ai", "content": text})
    data = data[-16:]
    try:
        with open(HISTORY_PATH, "w") as f:
            json.dump(data, f, indent=2)
    except Exception:
        pass

# Define Agent state
class AgentState(TypedDict):
    messages: Annotated[list, add_messages]

# Create tool map for execution
tool_map = {tool.name: tool for tool in ALL_TOOLS}

def config_int(config: dict, key: str, default: int) -> int:
    try:
        value = int(config.get(key, default))
        return value if value > 0 else default
    except (TypeError, ValueError):
        return default

def config_float(config: dict, key: str, default: float) -> float:
    try:
        value = float(config.get(key, default))
        return value if value > 0 else default
    except (TypeError, ValueError):
        return default

def content_to_text(content) -> str:
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        parts = []
        for item in content:
            if isinstance(item, dict) and "text" in item:
                parts.append(str(item["text"]))
            else:
                parts.append(str(item))
        return "".join(parts)
    return "" if content is None else str(content)

def run_agent(query: str):
    config = load_config()
    api_key = get_api_key(config)
    request_timeout = config_float(config, "request_timeout_seconds", 30.0)
    max_retries = config_int(config, "max_retries", 1)
    graph_recursion_limit = config_int(config, "graph_recursion_limit", 8)
    max_tool_rounds = config_int(config, "max_tool_rounds", 3)
    max_tool_calls_per_round = config_int(config, "max_tool_calls_per_round", 4)
    
    if not api_key:
        print("Error: OpenAI API key not found. Please set OPENAI_API_KEY environment variable or save it in ~/.roamer/config.json")
        send_roamer_state("idle")
        sys.exit(1)
        
    # Init SQLite memory database
    init_db()
    
    # Init clients
    client = OpenAI(
        api_key=api_key,
        timeout=request_timeout,
        max_retries=max_retries,
    )
    model = ChatOpenAI(
        model=config["model"],
        api_key=api_key,
        timeout=request_timeout,
        max_retries=max_retries,
        max_completion_tokens=config_int(config, "max_tokens", 1000),
        stream_chunk_timeout=request_timeout,
    )
    
    # Bind tools to model
    model_with_tools = model.bind_tools(ALL_TOOLS)
    
    # 1. Fetch relevant memories from sqlite-vec
    memories = []
    if config.get("memory_enabled", True):
        try:
            memories = query_memory(client, query, limit=3)
        except Exception as e:
            print(f"🐾 Memory lookup skipped: {e}")
    memory_context = ""
    if memories:
        memory_context = "\n\nRelevant past memories:\n" + "\n".join(
            f"- [{m['timestamp']}] {m['content']}" for m in memories
        )
        
    # 2. Setup system prompt
    system_prompt = config["system_prompt"] + memory_context
    
    # 3. Define LangGraph nodes
    tool_round_counter = {"count": 0}

    def call_model(state: AgentState):
        send_roamer_state("thinking")
        messages = state["messages"]
        
        # Prepend system prompt fresh (removing any old SystemMessages)
        clean_messages = [m for m in messages if not isinstance(m, SystemMessage)]
        messages = [SystemMessage(content=system_prompt)] + clean_messages
            
        response = None
        for chunk in model_with_tools.stream(messages):
            if response is None:
                response = chunk
            else:
                response += chunk
                
            if chunk.content:
                partial_text = content_to_text(response.content)
                send_roamer_text(partial_text)
                print(content_to_text(chunk.content), end="", flush=True)
                
        if response and content_to_text(response.content):
            print() # Print final newline
            
        return {"messages": [response]}
        
    def execute_tools(state: AgentState):
        send_roamer_state("looping")
        tool_round_counter["count"] += 1
        last_message = state["messages"][-1]
        tool_messages = []

        if tool_round_counter["count"] > max_tool_rounds:
            for tool_call in last_message.tool_calls:
                tool_messages.append(
                    ToolMessage(
                        content="Tool loop budget exhausted. Stop calling tools and answer the user with what is known.",
                        tool_call_id=tool_call["id"],
                        name=tool_call["name"]
                    )
                )
            return {"messages": tool_messages}
        
        for index, tool_call in enumerate(last_message.tool_calls):
            tool_name = tool_call["name"]
            tool_args = tool_call["args"]
            if index >= max_tool_calls_per_round:
                tool_messages.append(
                    ToolMessage(
                        content="Tool call skipped because the per-round tool budget was reached.",
                        tool_call_id=tool_call["id"],
                        name=tool_name
                    )
                )
                continue

            tool = tool_map[tool_name]
            
            # Inject OpenAI client for screenshot analysis if requested
            if tool_name == "capture_and_analyze_screen":
                tool_args = {"client_ref": client}
                
            print(f"🐾 Tool Call: {tool_name}({tool_args})")
            
            try:
                # Execute tool
                result = tool.invoke(tool_args)
            except Exception as e:
                result = f"Error executing tool: {e}"
                
            tool_messages.append(
                ToolMessage(
                    content=str(result),
                    tool_call_id=tool_call["id"],
                    name=tool_name
                )
            )
        return {"messages": tool_messages}
        
    # Define routing edge
    def should_continue(state: AgentState):
        last_message = state["messages"][-1]
        if hasattr(last_message, "tool_calls") and last_message.tool_calls:
            return "execute_tools"
        return END
        
    # 4. Construct LangGraph state machine
    workflow = StateGraph(AgentState)
    
    workflow.add_node("call_model", call_model)
    workflow.add_node("execute_tools", execute_tools)
    
    workflow.set_entry_point("call_model")
    workflow.add_conditional_edges(
        "call_model",
        should_continue,
        {
            "execute_tools": "execute_tools",
            END: END
        }
    )
    workflow.add_edge("execute_tools", "call_model")
    
    app = workflow.compile()
    
    # 5. Load history & Execute agent
    history = load_history()
    history.append(HumanMessage(content=query))
    
    print(f"🐾 Querying agent: '{query}'")
    initial_state = {"messages": history}
    
    try:
        final_state = app.invoke(
            initial_state,
            {"recursion_limit": graph_recursion_limit}
        )
        final_response = content_to_text(final_state["messages"][-1].content)
        if not final_response:
            final_response = "I finished, but I did not receive a text response from the model."
    except GraphRecursionError:
        final_state = initial_state
        final_response = "I hit my tool loop limit before finishing. Try asking again with a smaller or more specific request."
    except Exception as e:
        final_state = initial_state
        final_response = f"Sorry, I hit an error while answering: {e}"
    
    # Save history
    if final_state is not initial_state:
        save_history(final_state["messages"])

    print(f"\n🐾 Response:\n{final_response}")
    send_roamer_text(final_response)
    send_roamer_state("done")
    
    # 6. Store interaction in sqlite-vec memory for long-term recall
    if config.get("memory_enabled", True):
        try:
            memory_text = f"User asked: {query}. Assistant responded: {final_response}"
            add_memory(client, memory_text, {"type": "conversation_turn"})
        except Exception as e:
            print(f"🐾 Memory write skipped: {e}")
    
    # Optional desktop notification for response
    try:
        subprocess.run(["notify-send", "🐾 Clawd", final_response], timeout=3)
    except:
        pass
        
    return final_response

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Roamer AI Agent Brain")
    parser.add_argument("--query", type=str, required=True, help="Input prompt or question for the agent")
    args = parser.parse_args()
    run_agent(args.query)
